//! Connection lifecycle, packet trace and saved state, shared by every Tauri command.

use std::fs::File;
use std::future::Future;
use std::pin::Pin;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use serphix::ble::{Ble, Found, Link, LinkEvent};
use serphix::media::{Pcm, Recorder};
use serphix::protocol::{hex, Incoming, Transmission};
use serphix::state::{Device, State, Store};
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, watch};

pub type Res<T> = Result<T, String>;

/// Longest hex dump kept per trace line.
const TRACE_BYTES: usize = 512;

/// Sent to the clock every time it connects, after the time.
const CONNECT_BRIGHTNESS: u8 = 0;
const CONNECT_VOLUME: u8 = 5;
/// How long to wait for the clock's own settings before sending the ones above anyway.
const SETTINGS_WAIT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    /// idle, scanning, connecting, connected, reconnecting
    pub state: String,
    pub device: Option<Device>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct TraceEntry {
    time: String,
    dir: &'static str,
    label: String,
    hex: String,
    len: usize,
}

#[derive(Debug, Clone, Serialize)]
struct Progress {
    label: String,
    sent: usize,
    total: usize,
    done: bool,
}

pub struct Core {
    ble: tokio::sync::Mutex<Option<Arc<Ble>>>,
    /// Serialises connection attempts.
    opening: tokio::sync::Mutex<()>,
    pub link: Mutex<Option<Arc<Link>>>,
    /// Bumped by every user connect/disconnect; reconnect loops stop when it changes.
    generation: AtomicU64,
    pub user_disconnect: AtomicBool,
    pub store: Mutex<Store>,
    pub recorder: Mutex<Option<Recorder>>,
    pub voices: Mutex<[Option<Pcm>; 3]>,
    pub image: Mutex<Option<Vec<u8>>>,
    /// Bumped each time the clock reports its settings.
    settings_seen: watch::Sender<u64>,
    trace: Mutex<Option<File>>,
    pub trace_path: Mutex<Option<PathBuf>>,
    data_dir: PathBuf,
    pub status: Mutex<Status>,
}

impl Core {
    pub fn new(data_dir: &Path) -> Core {
        Core {
            ble: Default::default(),
            opening: Default::default(),
            link: Mutex::new(None),
            generation: AtomicU64::new(0),
            user_disconnect: AtomicBool::new(false),
            store: Mutex::new(Store::open(data_dir)),
            recorder: Mutex::new(None),
            voices: Mutex::new(Default::default()),
            image: Mutex::new(None),
            settings_seen: watch::Sender::new(0),
            trace: Mutex::new(None),
            trace_path: Mutex::new(None),
            data_dir: data_dir.to_path_buf(),
            status: Mutex::new(Status { state: "idle".into(), device: None, message: None }),
        }
    }

    // ---- state -------------------------------------------------------------------------

    /// Changes the saved state, writes it to disk and tells the UI.
    pub fn edit(&self, app: &AppHandle, f: impl FnOnce(&mut State)) -> Res<()> {
        let snapshot = {
            let mut store = self.store.lock().unwrap();
            f(&mut store.state);
            store.save().map_err(|e| format!("{e:#}"))?;
            store.state.clone()
        };
        let _ = app.emit("state", snapshot);
        Ok(())
    }

    fn set_status(&self, app: &AppHandle, state: &str, device: Option<Device>, message: Option<String>) {
        let s = Status { state: state.into(), device, message };
        *self.status.lock().unwrap() = s.clone();
        let _ = app.emit("status", s);
    }

    // ---- trace -------------------------------------------------------------------------

    fn trace(&self, app: &AppHandle, dir: &'static str, label: impl Into<String>, data: &[u8]) {
        let mut h = hex(&data[..data.len().min(TRACE_BYTES)]);
        if data.len() > TRACE_BYTES {
            h.push_str(&format!(" … (+{} bytes)", data.len() - TRACE_BYTES));
        }
        let e = TraceEntry {
            time: chrono::Local::now().format("%H:%M:%S%.3f").to_string(),
            dir,
            label: label.into(),
            hex: h,
            len: data.len(),
        };
        if let Some(f) = self.trace.lock().unwrap().as_mut() {
            let _ = writeln!(f, "{} {:5} {} [{}] {}", e.time, e.dir, e.label, e.len, e.hex);
        }
        let _ = app.emit("trace", e);
    }

    fn note(&self, app: &AppHandle, label: impl Into<String>) {
        self.trace(app, "info", label, &[]);
    }

    pub fn start_trace_file(&self, dir: Option<PathBuf>) -> anyhow::Result<PathBuf> {
        let dir = dir.unwrap_or_else(|| self.data_dir.join("logs"));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("trace-{}.log", chrono::Local::now().format("%Y%m%d-%H%M%S")));
        let file = File::create(&path)?;
        *self.trace.lock().unwrap() = Some(file);
        *self.trace_path.lock().unwrap() = Some(path.clone());
        Ok(path)
    }

    pub fn set_trace_file(&self, _app: &AppHandle, on: bool) -> anyhow::Result<Option<String>> {
        if on {
            if let Some(p) = self.trace_path.lock().unwrap().as_ref() {
                if self.trace.lock().unwrap().is_some() {
                    return Ok(Some(p.display().to_string()));
                }
            }
            Ok(Some(self.start_trace_file(None)?.display().to_string()))
        } else {
            *self.trace.lock().unwrap() = None;
            *self.trace_path.lock().unwrap() = None;
            Ok(None)
        }
    }

    // ---- connection --------------------------------------------------------------------

    async fn ble(&self) -> Res<Arc<Ble>> {
        let mut ble = self.ble.lock().await;
        if let Some(b) = ble.as_ref() {
            return Ok(b.clone());
        }
        let b = Arc::new(Ble::new().await.map_err(|e| format!("{e:#}"))?);
        *ble = Some(b.clone());
        Ok(b)
    }

    /// Alarms, plans and settings are read back from the clock on connect, so they are only
    /// changed while connected; offline edits would be overwritten.
    pub fn require_link(&self) -> Res<()> {
        self.current_link().map(|_| ()).ok_or_else(|| "Connect to the clock first.".to_string())
    }

    fn current_link(&self) -> Option<Arc<Link>> {
        self.link.lock().unwrap().clone()
    }

    pub async fn scan(&self, app: &AppHandle, all: bool) -> Res<Vec<Found>> {
        let ble = self.ble().await?;
        let idle = self.current_link().is_none();
        let before = self.status.lock().unwrap().clone();
        if idle {
            self.set_status(app, "scanning", None, None);
        }
        let r = ble.scan(Duration::from_secs(5), all).await.map_err(|e| format!("{e:#}"));
        if idle && self.status.lock().unwrap().state == "scanning" {
            self.set_status(app, &before.state, before.device, before.message);
        }
        r
    }

    /// A connect the user asked for.
    pub async fn connect(self: &Arc<Self>, app: &AppHandle, id: String, name: String) -> Res<()> {
        self.user_disconnect.store(false, Ordering::SeqCst);
        let gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let dev = Device { id, name };
        let r = self.open(app, dev.clone(), gen).await;
        if let Err(e) = &r {
            self.set_status(app, "idle", Some(dev), Some(e.clone()));
        }
        r
    }

    pub async fn disconnect(&self, app: &AppHandle, message: Option<String>) {
        self.user_disconnect.store(true, Ordering::SeqCst);
        self.generation.fetch_add(1, Ordering::SeqCst);
        let link = self.link.lock().unwrap().take();
        let dev = self.status.lock().unwrap().device.clone();
        if let Some(link) = link {
            link.disconnect().await;
            self.note(app, "disconnected");
        }
        self.set_status(app, "idle", dev, message);
    }

    /// For app exit: disconnects, then waits for a connect that is under way to notice it was
    /// cancelled and close its own link.
    pub async fn shutdown(&self, app: &AppHandle) {
        self.disconnect(app, None).await;
        let _ = self.opening.lock().await;
    }

    /// Opens a link unless `gen` is no longer current.
    async fn open(self: &Arc<Self>, app: &AppHandle, dev: Device, gen: u64) -> Res<()> {
        let _guard = self.opening.lock().await;
        if self.generation.load(Ordering::SeqCst) != gen {
            return Err("cancelled".into());
        }
        if let Some(old) = self.link.lock().unwrap().take() {
            tokio::spawn(async move { old.disconnect().await });
        }
        let ble = self.ble().await?;
        self.set_status(app, "connecting", Some(dev.clone()), None);
        self.note(app, format!("connecting to {} ({})", dev.name, dev.id));
        let (tx, rx) = mpsc::unbounded_channel();
        let link = Arc::new(ble.connect(&dev.id, tx).await.map_err(|e| format!("{e:#}"))?);
        if self.generation.load(Ordering::SeqCst) != gen {
            link.disconnect().await;
            return Err("cancelled".into());
        }
        let dev = Device { id: dev.id, name: if link.name.is_empty() { dev.name } else { link.name.clone() } };
        *self.link.lock().unwrap() = Some(link.clone());
        self.note(app, format!("connected; writing to {}", link.write_uuid()));
        // As the app does on connect: the clock is the source of truth for alarms and plans.
        self.edit(app, |s| {
            s.forget_device_lists();
            s.last_device = Some(dev.clone());
        })?;
        self.set_status(app, "connected", Some(dev.clone()), None);

        let me = self.clone();
        let app2 = app.clone();
        let link2 = link.clone();
        let settings_seen = self.settings_seen.subscribe();
        tokio::spawn(async move { me.events(app2, rx, link2, dev).await });

        tokio::time::sleep(Duration::from_millis(100)).await;
        self.send(app, serphix::commands::set_time(chrono::Local::now().naive_local())).await?;
        // In the background, so neither the connect nor closing the app waits for the clock.
        tokio::spawn(self.clone().apply_connect_settings(app.clone(), link, settings_seen));
        Ok(())
    }

    /// Sets the brightness and volume the user wants on every connect. Waits for the clock's
    /// settings first: they hold the old values and would overwrite the new ones in the UI.
    async fn apply_connect_settings(self: Arc<Self>, app: AppHandle, link: Arc<Link>, mut settings_seen: watch::Receiver<u64>) {
        if tokio::time::timeout(SETTINGS_WAIT, settings_seen.changed()).await.is_err() {
            self.note(&app, "the clock sent no settings; setting brightness and volume anyway");
        }
        let still_current = || self.current_link().is_some_and(|l| Arc::ptr_eq(&l, &link));
        if still_current() && self.send(&app, serphix::commands::brightness(CONNECT_BRIGHTNESS)).await.is_ok() {
            let _ = self.edit(&app, |s| s.settings.screen_brightness = CONNECT_BRIGHTNESS);
        }
        if still_current() && self.send(&app, serphix::commands::voice_volume(CONNECT_VOLUME)).await.is_ok() {
            let _ = self.edit(&app, |s| s.settings.voice_value = CONNECT_VOLUME);
        }
    }

    async fn events(self: Arc<Self>, app: AppHandle, mut rx: mpsc::UnboundedReceiver<LinkEvent>, link: Arc<Link>, dev: Device) {
        while let Some(ev) = rx.recv().await {
            match ev {
                LinkEvent::Rx(b) => self.trace(&app, "rx", "notify", &b),
                LinkEvent::Message(m) => {
                    if self.handle(&app, m).await {
                        return;
                    }
                }
                LinkEvent::Disconnected => {
                    let is_current = self.current_link().is_some_and(|l| Arc::ptr_eq(&l, &link));
                    if !is_current {
                        return;
                    }
                    *self.link.lock().unwrap() = None;
                    self.note(&app, "link lost");
                    let auto = self.store.lock().unwrap().state.auto_reconnect;
                    if auto && !self.user_disconnect.load(Ordering::SeqCst) {
                        tokio::spawn(self.clone().reconnect_loop(app.clone(), dev, false));
                    } else {
                        self.set_status(&app, "idle", Some(dev), Some("Connection lost.".into()));
                    }
                    return;
                }
            }
        }
    }

    /// Applies a message from the clock. Returns true when the link should be dropped.
    async fn handle(&self, app: &AppHandle, m: Incoming) -> bool {
        match m {
            Incoming::Settings(v) => {
                self.note(app, format!("settings: {v}"));
                let _ = self.edit(app, |s| s.settings.apply(&v));
                self.settings_seen.send_modify(|n| *n += 1);
            }
            Incoming::Alarms(v) => {
                self.note(app, format!("alarms: {v}"));
                let _ = self.edit(app, |s| s.apply_alarms(&v));
            }
            Incoming::Plan { slot, body } => {
                self.note(app, format!("plan slot {slot}: {body}"));
                let _ = self.edit(app, |s| s.apply_plan(slot, &body));
            }
            Incoming::Presets(v) => {
                self.note(app, format!("presets: {v}"));
                let _ = self.edit(app, |s| s.presets.apply(&v));
            }
            Incoming::DisconnectRequest => {
                self.note(app, "the clock asked to disconnect (0x50)");
                self.disconnect(app, Some("The clock asked to disconnect.".into())).await;
                return true;
            }
            Incoming::Unparsed { kind, text } => self.note(app, format!("unparsed 0x{kind:02x}: {text}")),
        }
        false
    }

    /// Keeps trying to reach `dev` until it connects or the user does something else.
    /// Boxed because it and `open` call each other through spawned tasks.
    pub fn reconnect_loop(self: Arc<Self>, app: AppHandle, dev: Device, at_start: bool) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(async move {
            let gen = self.generation.load(Ordering::SeqCst);
            let mut wait = Duration::from_secs(if at_start { 0 } else { 2 });
            loop {
                self.set_status(&app, "reconnecting", Some(dev.clone()), None);
                tokio::time::sleep(wait).await;
                if self.generation.load(Ordering::SeqCst) != gen || self.user_disconnect.load(Ordering::SeqCst) {
                    return;
                }
                match self.open(&app, dev.clone(), gen).await {
                    Ok(()) => return,
                    Err(e) if e == "cancelled" => return,
                    Err(e) => {
                        self.note(&app, format!("reconnect failed: {e}"));
                        if self.generation.load(Ordering::SeqCst) != gen {
                            return;
                        }
                        self.set_status(&app, "reconnecting", Some(dev.clone()), Some(e));
                    }
                }
                wait = (wait * 2).clamp(Duration::from_secs(3), Duration::from_secs(20));
            }
        })
    }

    // ---- sending -----------------------------------------------------------------------

    /// Sends one command to the clock, tracing it and reporting progress for big uploads.
    pub async fn send(&self, app: &AppHandle, t: Transmission) -> Res<()> {
        let link = self.current_link().ok_or("Not connected to a clock.")?;
        let frame = t.frame();
        self.trace(app, "tx", format!("0x{:02x} {}", t.cmd, t.label), &frame);
        let big = frame.len() > 1000;
        let label = t.label.clone();
        let mut last_pct = usize::MAX;
        let r = link
            .send(&t, |sent, total| {
                if !big || total == 0 {
                    return;
                }
                let pct = sent * 100 / total;
                if pct != last_pct {
                    last_pct = pct;
                    let _ = app.emit("progress", Progress { label: label.clone(), sent, total, done: false });
                }
            })
            .await
            .map_err(|e| format!("{e:#}"));
        if big {
            let _ = app.emit("progress", Progress { label, sent: frame.len(), total: frame.len(), done: true });
        }
        if let Err(e) = &r {
            self.trace(app, "error", e.clone(), &[]);
        }
        r
    }
}
