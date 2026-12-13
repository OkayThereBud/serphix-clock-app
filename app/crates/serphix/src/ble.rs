//! Bluetooth LE link to the clock, done the way `com.vise.baseble` is set up in the app.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use btleplug::api::{Central, CentralEvent, CharPropFlags, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType};
use btleplug::api::BDAddr;
use btleplug::platform::{Adapter, Manager, Peripheral, PeripheralId};
use futures::StreamExt;
use serde::Serialize;
use tokio::sync::{mpsc, Mutex};
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::protocol::{Incoming, Reassembler, Transmission};

/// Devices whose name contains this are clocks (`BleDevAdapter` filter).
pub const NAME_FILTER: &str = "SERPHIX";
/// Write characteristic the app falls back to.
pub const FALLBACK_WRITE: Uuid = Uuid::from_u128(0x0000ae01_0000_1000_8000_00805f9b34fb);

#[derive(Debug, Clone, Serialize)]
pub struct Found {
    pub id: String,
    pub name: String,
    pub rssi: Option<i16>,
    pub is_clock: bool,
}

/// Things the link reports while it is up.
#[derive(Debug, Clone)]
pub enum LinkEvent {
    /// Raw notification bytes.
    Rx(Vec<u8>),
    /// A complete clock → app frame.
    Message(Incoming),
    /// The link went down (by either side).
    Disconnected,
}

pub struct Ble {
    adapter: Adapter,
}

fn peripheral_name(props: &btleplug::api::PeripheralProperties) -> String {
    props.local_name.clone().or_else(|| props.advertisement_name.clone()).unwrap_or_default()
}

impl Ble {
    /// Opens the first Bluetooth adapter.
    pub async fn new() -> Result<Ble> {
        let manager = Manager::new().await.context("Bluetooth is not available")?;
        let adapter = manager
            .adapters()
            .await
            .context("could not list Bluetooth adapters")?
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("No Bluetooth adapter found. Check that Bluetooth is turned on in Windows settings."))?;
        Ok(Ble { adapter })
    }

    /// Scans for `duration`. Lists clocks first; other named devices too when `all` is set.
    pub async fn scan(&self, duration: Duration, all: bool) -> Result<Vec<Found>> {
        self.adapter.start_scan(ScanFilter::default()).await.context("could not start scanning (is Bluetooth on?)")?;
        tokio::time::sleep(duration).await;
        let _ = self.adapter.stop_scan().await;
        let mut out = Vec::new();
        for p in self.adapter.peripherals().await? {
            let Ok(Some(props)) = p.properties().await else { continue };
            let name = peripheral_name(&props);
            let is_clock = name.to_uppercase().contains(NAME_FILTER);
            if is_clock || (all && !name.is_empty()) {
                out.push(Found { id: p.id().to_string(), name, rssi: props.rssi, is_clock });
            }
        }
        out.sort_by(|a, b| b.is_clock.cmp(&a.is_clock).then(b.rssi.cmp(&a.rssi)));
        Ok(out)
    }

    async fn by_address(&self, id: &str) -> Option<Peripheral> {
        let addr: BDAddr = id.parse().ok()?;
        self.adapter.add_peripheral(&PeripheralId::from(addr)).await.ok()
    }

    async fn find(&self, id: &str) -> Result<Option<Peripheral>> {
        Ok(self.adapter.peripherals().await?.into_iter().find(|p| p.id().to_string() == id))
    }

    /// Connects to a device found by [`Ble::scan`] (scanning briefly again if Windows forgot it),
    /// subscribes to every notify characteristic and picks the write characteristic.
    pub async fn connect(&self, id: &str, events: mpsc::UnboundedSender<LinkEvent>) -> Result<Link> {
        let peripheral = match self.find(id).await? {
            Some(p) => p,
            None => {
                self.scan(Duration::from_secs(4), true).await?;
                match self.find(id).await? {
                    Some(p) => p,
                    // A clock that is still linked to Windows (for example after the app was
                    // killed) does not advertise, so a scan can't see it. Open it by address,
                    // which also takes over a link Windows is still holding.
                    None => self.by_address(id).await.ok_or_else(|| anyhow!("the clock is not in range"))?,
                }
            }
        };
        let name = match peripheral.properties().await {
            Ok(Some(p)) => peripheral_name(&p),
            _ => String::new(),
        };
        if !peripheral.is_connected().await.unwrap_or(false) {
            tokio::time::timeout(Duration::from_secs(15), peripheral.connect())
                .await
                .map_err(|_| anyhow!("timed out connecting"))?
                .context("could not connect")?;
        }
        peripheral.discover_services().await.context("could not read the clock's services")?;
        let chars = peripheral.characteristics();

        let write = chars
            .iter()
            .find(|c| c.properties.contains(CharPropFlags::WRITE_WITHOUT_RESPONSE))
            .or_else(|| chars.iter().find(|c| c.uuid == FALLBACK_WRITE))
            .cloned();
        let Some(write) = write else {
            let _ = peripheral.disconnect().await;
            bail!("the device has no write characteristic; is it a SERPHIX clock?");
        };
        let write_type = if write.properties.contains(CharPropFlags::WRITE_WITHOUT_RESPONSE) {
            WriteType::WithoutResponse
        } else {
            WriteType::WithResponse
        };

        let done = Arc::new(AtomicBool::new(false));
        let mut tasks = Vec::new();

        let mut notes = peripheral.notifications().await.context("could not listen for notifications")?;
        let mut subscribed = Vec::new();
        for c in chars.iter().filter(|c| c.properties.contains(CharPropFlags::NOTIFY)) {
            if peripheral.subscribe(c).await.is_ok() {
                subscribed.push(c.clone());
            }
        }
        if subscribed.is_empty() {
            let _ = peripheral.disconnect().await;
            bail!("could not subscribe to the clock's notifications");
        }

        {
            let events = events.clone();
            let done = done.clone();
            tasks.push(tokio::spawn(async move {
                let mut asm = Reassembler::new();
                while let Some(n) = notes.next().await {
                    let _ = events.send(LinkEvent::Rx(n.value.clone()));
                    if let Some(msg) = asm.push(&n.value) {
                        let _ = events.send(LinkEvent::Message(msg));
                    }
                }
                if !done.swap(true, Ordering::SeqCst) {
                    let _ = events.send(LinkEvent::Disconnected);
                }
            }));
        }
        {
            let mut central = self.adapter.events().await?;
            let pid = peripheral.id();
            let done = done.clone();
            tasks.push(tokio::spawn(async move {
                while let Some(e) = central.next().await {
                    if matches!(&e, CentralEvent::DeviceDisconnected(id) if *id == pid) {
                        break;
                    }
                }
                if !done.swap(true, Ordering::SeqCst) {
                    let _ = events.send(LinkEvent::Disconnected);
                }
            }));
        }

        Ok(Link {
            id: id.to_string(),
            name,
            peripheral,
            write,
            write_type,
            subscribed,
            lock: Mutex::new(()),
            cancel: AtomicBool::new(false),
            done,
            tasks,
        })
    }
}

/// An open connection to a clock.
pub struct Link {
    pub id: String,
    pub name: String,
    peripheral: Peripheral,
    write: Characteristic,
    write_type: WriteType,
    subscribed: Vec<Characteristic>,
    lock: Mutex<()>,
    cancel: AtomicBool,
    done: Arc<AtomicBool>,
    tasks: Vec<JoinHandle<()>>,
}

impl Link {
    /// The write characteristic's UUID, for the trace.
    pub fn write_uuid(&self) -> Uuid {
        self.write.uuid
    }

    /// Sends one command with the app's pacing. Commands never interleave.
    /// `progress(sent, total)` is called after each write.
    pub async fn send(&self, t: &Transmission, mut progress: impl FnMut(usize, usize)) -> Result<()> {
        let _guard = self.lock.lock().await;
        self.cancel.store(false, Ordering::SeqCst);
        let total: usize = t.writes.iter().map(|w| w.data.len()).sum();
        let mut sent = 0;
        for w in &t.writes {
            if self.cancel.load(Ordering::SeqCst) {
                bail!("cancelled");
            }
            if self.done.load(Ordering::SeqCst) {
                bail!("not connected");
            }
            let r = self.peripheral.write(&self.write, &w.data, self.write_type).await;
            match r {
                Ok(()) => {}
                // The app's leading empty write is a no-op on some stacks; carry on without it.
                Err(_) if w.data.is_empty() => {}
                Err(e) => return Err(e).with_context(|| format!("write failed after {sent} of {total} bytes")),
            }
            sent += w.data.len();
            progress(sent, total);
            if !w.pause_after.is_zero() {
                tokio::time::sleep(w.pause_after).await;
            }
        }
        Ok(())
    }

    /// Stops a long upload at the next write.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn is_up(&self) -> bool {
        !self.done.load(Ordering::SeqCst)
    }

    /// Disconnects. No `Disconnected` event is sent for a disconnect we asked for.
    ///
    /// Notifications are switched off first: Windows only drops the radio link once nothing
    /// needs it, and the clock takes one connection at a time and stops advertising while it
    /// has one. Each step is time-limited so closing the app never hangs on a dead link.
    pub async fn disconnect(&self) {
        self.done.store(true, Ordering::SeqCst);
        self.cancel();
        // Let a write that is in progress finish its current chunk.
        let _guard = tokio::time::timeout(Duration::from_millis(500), self.lock.lock()).await;
        for c in &self.subscribed {
            let _ = tokio::time::timeout(Duration::from_millis(800), self.peripheral.unsubscribe(c)).await;
        }
        let _ = tokio::time::timeout(Duration::from_secs(2), self.peripheral.disconnect()).await;
        for t in &self.tasks {
            t.abort();
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
}
