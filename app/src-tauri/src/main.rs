#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod session;

use std::sync::atomic::Ordering;
use std::sync::Arc;

use serphix::commands::{self as c, Alarm, Plan, RunState, WorkoutControl};
use serphix::media::{self, Pcm, Recorder};
use serphix::state::{OnConnect, Presets, Settings, State};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

use crate::session::{Core, Res};

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn ferr(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[tauri::command]
fn get_state(core: tauri::State<'_, Arc<Core>>) -> State {
    core.store.lock().unwrap().state.clone()
}

#[tauri::command]
fn get_status(core: tauri::State<'_, Arc<Core>>) -> session::Status {
    core.status.lock().unwrap().clone()
}

#[tauri::command]
async fn scan(app: AppHandle, all: bool) -> Res<Vec<serphix::ble::Found>> {
    let core = app.state::<Arc<Core>>().inner().clone();
    core.scan(&app, all).await
}

#[tauri::command]
async fn connect(app: AppHandle, id: String, name: String) -> Res<()> {
    let core = app.state::<Arc<Core>>().inner().clone();
    core.connect(&app, id, name).await
}

#[tauri::command]
async fn disconnect(app: AppHandle) -> Res<()> {
    let core = app.state::<Arc<Core>>().inner().clone();
    core.disconnect(&app, None).await;
    Ok(())
}

#[tauri::command]
fn set_auto_reconnect(app: AppHandle, on: bool) -> Res<()> {
    let core = app.state::<Arc<Core>>();
    core.edit(&app, |s| s.auto_reconnect = on)
}

/// Saves what to set on every connect. Used from the next connect on.
#[tauri::command]
fn set_on_connect(app: AppHandle, on_connect: OnConnect) -> Res<()> {
    app.state::<Arc<Core>>().edit(&app, |s| s.on_connect = on_connect)
}

/// Raw command panel: either `{cmd, json}` framed like the app's JSON commands,
/// or `hex` bytes sent exactly as typed.
#[tauri::command]
async fn raw_command(app: AppHandle, cmd: Option<u8>, json: Option<String>, hex: Option<String>) -> Res<()> {
    use serphix::protocol::{json_command, raw_bytes, MAX_JSON};
    let core = app.state::<Arc<Core>>().inner().clone();
    core.require_link()?;
    let t = match (cmd, json, hex) {
        (Some(cmd), Some(json), None) => {
            let body: serde_json::Value = serde_json::from_str(&json).map_err(|e| format!("Not valid JSON: {e}"))?;
            let len = serde_json::to_vec(&body).map_err(err)?.len();
            if len > MAX_JSON {
                return Err(format!("JSON is {len} bytes; the frame allows {MAX_JSON}."));
            }
            json_command(cmd, "raw", &body)
        }
        (None, None, Some(hex)) => {
            let digits: String = hex.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
            let digits = digits.replace("0x", "");
            if digits.is_empty() || digits.len() % 2 != 0 {
                return Err("Hex needs an even number of digits, like 7F 2A 00 07.".into());
            }
            let bytes = (0..digits.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&digits[i..i + 2], 16))
                .collect::<Result<Vec<u8>, _>>()
                .map_err(|_| "Hex may only contain 0-9 and A-F.".to_string())?;
            if bytes.len() > 4096 {
                return Err("Keep raw hex under 4096 bytes.".into());
            }
            raw_bytes("raw hex", &bytes)
        }
        _ => return Err("Give a command code with JSON, or hex bytes.".into()),
    };
    core.send(&app, t).await
}

#[tauri::command]
async fn sync_time(app: AppHandle) -> Res<()> {
    let core = app.state::<Arc<Core>>().inner().clone();
    core.send(&app, c::set_time(chrono::Local::now().naive_local())).await
}

#[tauri::command]
async fn stopwatch(app: AppHandle, state: RunState) -> Res<()> {
    let core = app.state::<Arc<Core>>().inner().clone();
    core.send(&app, c::stopwatch(state)).await
}

#[tauri::command]
async fn countdown(app: AppHandle, state: RunState, hour: u32, minute: u32, second: u32) -> Res<()> {
    let core = app.state::<Arc<Core>>().inner().clone();
    core.send(&app, c::countdown(state, hour.min(23), minute.min(59), second.min(59))).await
}

#[tauri::command]
async fn save_alarms(app: AppHandle, alarms: Vec<Alarm>) -> Res<()> {
    if alarms.iter().filter(|a| a.switch_alarm_clock != 0).count() > 10 {
        return Err("The clock holds at most 10 alarms.".into());
    }
    let core = app.state::<Arc<Core>>().inner().clone();
    core.require_link()?;
    core.edit(&app, |s| s.alarms = alarms.clone())?;
    core.send(&app, c::alarms(&alarms)).await
}

#[tauri::command]
fn save_presets(app: AppHandle, presets: Presets) -> Res<()> {
    app.state::<Arc<Core>>().edit(&app, |s| s.presets = presets)
}

#[tauri::command]
async fn start_workout(app: AppHandle, plan: Plan) -> Res<()> {
    let core = app.state::<Arc<Core>>().inner().clone();
    core.edit(&app, |s| match &plan {
        Plan::Tabata(t) => s.presets.tabata = t.clone(),
        Plan::Emom(e) => s.presets.emom = e.clone(),
        Plan::Amrap(a) => s.presets.amrap = a.clone(),
        Plan::Custom(_) => {}
    })?;
    core.send(&app, plan.start()).await
}

#[tauri::command]
async fn start_slot(app: AppHandle, slot: u8) -> Res<()> {
    let core = app.state::<Arc<Core>>().inner().clone();
    let plan = {
        let store = core.store.lock().unwrap();
        let body = store.state.plans.get(slot as usize - 1).cloned().flatten().ok_or("That slot is empty.")?;
        Plan::from_slot_body(&body).ok_or("The plan in that slot is not one this program understands.")?
    };
    core.send(&app, plan.start()).await
}

/// Saves to `slot` (1–9), or to the first empty slot. Returns the slot used.
#[tauri::command]
async fn save_plan(app: AppHandle, slot: Option<u8>, plan: Plan) -> Res<u8> {
    let core = app.state::<Arc<Core>>().inner().clone();
    core.require_link()?;
    let slot = match slot {
        Some(s) if (1..=9).contains(&s) => s,
        Some(_) => return Err("Plan slots are 1 to 9.".into()),
        None => {
            let store = core.store.lock().unwrap();
            let free = store.state.plans.iter().position(Option::is_none).ok_or("All 9 plan slots are full. Delete one first.")?;
            free as u8 + 1
        }
    };
    core.edit(&app, |s| s.plans[slot as usize - 1] = Some(plan.slot_body(slot)))?;
    core.send(&app, c::save_plan(slot, &plan)).await?;
    Ok(slot)
}

#[tauri::command]
async fn delete_plan(app: AppHandle, slot: u8) -> Res<()> {
    if !(1..=9).contains(&slot) {
        return Err("Plan slots are 1 to 9.".into());
    }
    let core = app.state::<Arc<Core>>().inner().clone();
    core.require_link()?;
    core.edit(&app, |s| s.plans[slot as usize - 1] = None)?;
    core.send(&app, c::delete_plan(slot)).await
}

/// Swaps slot `slot` with its neighbour and sends the new order.
#[tauri::command]
async fn move_plan(app: AppHandle, slot: u8, up: bool) -> Res<()> {
    let i = slot as usize - 1;
    let j = if up { i.checked_sub(1) } else { Some(i + 1).filter(|j| *j < 9) };
    let Some(j) = j else { return Ok(()) };
    let core = app.state::<Arc<Core>>().inner().clone();
    core.require_link()?;
    let mut slots = Default::default();
    core.edit(&app, |s| {
        s.plans.swap(i, j);
        for (n, p) in s.plans.iter_mut().enumerate() {
            if let Some(serde_json::Value::Object(o)) = p {
                if o.contains_key("exercise_num") {
                    o.insert("exercise_num".into(), (n as u64 + 1).into());
                }
            }
        }
        slots = s.plans.clone();
    })?;
    core.send(&app, c::reorder_plans(&slots)).await
}

#[tauri::command]
async fn workout_control(app: AppHandle, control: WorkoutControl) -> Res<()> {
    let core = app.state::<Arc<Core>>().inner().clone();
    core.send(&app, c::workout_control(control)).await
}

/// Stores the settings and sends whatever changed.
#[tauri::command]
async fn update_settings(app: AppHandle, settings: Settings) -> Res<()> {
    let core = app.state::<Arc<Core>>().inner().clone();
    core.require_link()?;
    let mut old = Settings::default();
    core.edit(&app, |s| old = std::mem::replace(&mut s.settings, settings.clone()))?;
    let new = settings;
    let mut out = Vec::new();
    if old.screen_brightness != new.screen_brightness {
        out.push(c::brightness(new.screen_brightness));
    }
    if old.screen_color != new.screen_color {
        out.push(c::screen_color(new.screen_color));
    }
    if old.sub_screen_color != new.sub_screen_color {
        out.push(c::sub_screen_color(new.sub_screen_color));
    }
    if old.voice_value != new.voice_value {
        out.push(c::voice_volume(new.voice_value));
    }
    if old.voice_tip != new.voice_tip {
        out.push(c::voice_type(new.voice_tip));
    }
    if old.temp_unit != new.temp_unit {
        out.push(c::temp_unit(new.temp_unit));
    }
    if old.chime != new.chime {
        out.push(c::chime(&new.chime));
    }
    if old.infrared_control != new.infrared_control {
        out.push(c::infrared(new.infrared_control));
    }
    if old.hour_clock != new.hour_clock {
        out.push(c::hour_clock(new.hour_clock == 12));
    }
    for t in out {
        core.send(&app, t).await?;
    }
    Ok(())
}

/// Sends every setting, e.g. after the clock was reset.
#[tauri::command]
async fn send_all_settings(app: AppHandle) -> Res<()> {
    let core = app.state::<Arc<Core>>().inner().clone();
    let s = core.store.lock().unwrap().state.settings.clone();
    for t in [
        c::brightness(s.screen_brightness),
        c::screen_color(s.screen_color),
        c::sub_screen_color(s.sub_screen_color),
        c::voice_volume(s.voice_value),
        c::voice_type(s.voice_tip),
        c::temp_unit(s.temp_unit),
        c::chime(&s.chime),
        c::infrared(s.infrared_control),
        c::hour_clock(s.hour_clock == 12),
    ] {
        core.send(&app, t).await?;
    }
    Ok(())
}

fn slot_index(slot: u8) -> Res<usize> {
    if (1..=3).contains(&slot) {
        Ok(slot as usize - 1)
    } else {
        Err("Voice slots are 1 to 3.".into())
    }
}

#[tauri::command]
fn record_start(core: tauri::State<'_, Arc<Core>>) -> Res<()> {
    let mut rec = core.recorder.lock().unwrap();
    if rec.is_some() {
        return Err("Already recording.".into());
    }
    *rec = Some(Recorder::start().map_err(ferr)?);
    Ok(())
}

/// Stops recording into voice slot `slot`. Returns the length in seconds.
#[tauri::command]
fn record_stop(core: tauri::State<'_, Arc<Core>>, slot: u8) -> Res<f32> {
    let i = slot_index(slot)?;
    let rec = core.recorder.lock().unwrap().take().ok_or("Not recording.")?;
    let pcm = rec.stop().map_err(ferr)?;
    let pcm = media::resample(&pcm, media::VOICE_RATE);
    let secs = pcm.seconds();
    core.voices.lock().unwrap()[i] = Some(pcm);
    Ok(secs)
}

fn raw_body(request: &Request<'_>) -> Res<Vec<u8>> {
    match request.body() {
        InvokeBody::Raw(b) => Ok(b.clone()),
        _ => Err("expected file bytes".into()),
    }
}

fn header(request: &Request<'_>, name: &str) -> Option<String> {
    request.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string)
}

/// Loads an audio file into a voice slot. Headers: `slot`, `ext`.
#[tauri::command]
fn import_voice(core: tauri::State<'_, Arc<Core>>, request: Request<'_>) -> Res<f32> {
    let slot: u8 = header(&request, "slot").and_then(|s| s.parse().ok()).ok_or("missing slot")?;
    let i = slot_index(slot)?;
    let ext = header(&request, "ext");
    let pcm = media::decode_audio(raw_body(&request)?, ext.as_deref()).map_err(ferr)?;
    let pcm = media::resample(&pcm, media::VOICE_RATE);
    let secs = pcm.seconds();
    core.voices.lock().unwrap()[i] = Some(pcm);
    Ok(secs)
}

/// The voice in a slot as WAV, for listening before upload.
#[tauri::command]
fn voice_preview(core: tauri::State<'_, Arc<Core>>, slot: u8) -> Res<Response> {
    let i = slot_index(slot)?;
    let voices = core.voices.lock().unwrap();
    let pcm = voices[i].as_ref().ok_or("Nothing recorded in that slot yet.")?;
    Ok(Response::new(media::wav(pcm)))
}

#[tauri::command]
fn voice_lengths(core: tauri::State<'_, Arc<Core>>) -> Vec<Option<f32>> {
    core.voices.lock().unwrap().iter().map(|v| v.as_ref().map(Pcm::seconds)).collect()
}

#[tauri::command]
async fn upload_voice(app: AppHandle, slot: u8) -> Res<usize> {
    let i = slot_index(slot)?;
    let core = app.state::<Arc<Core>>().inner().clone();
    let pcm = core.voices.lock().unwrap()[i].clone().ok_or("Record or import something for that slot first.")?;
    let mp3 = tokio::task::spawn_blocking(move || media::voice_mp3(&pcm)).await.map_err(err)?.map_err(ferr)?;
    let len = mp3.len();
    core.send(&app, c::upload_voice(slot, &mp3)).await?;
    Ok(len)
}

#[tauri::command]
async fn play_voice(app: AppHandle, slot: u8) -> Res<()> {
    slot_index(slot)?;
    let core = app.state::<Arc<Core>>().inner().clone();
    core.send(&app, c::play_voice(slot)).await
}

/// Converts a picture for the standby screen. Returns a PNG preview of the 320×480 result.
#[tauri::command]
fn prepare_image(core: tauri::State<'_, Arc<Core>>, request: Request<'_>) -> Res<Response> {
    let (rgb, png) = media::standby_image(&raw_body(&request)?).map_err(ferr)?;
    *core.image.lock().unwrap() = Some(rgb);
    Ok(Response::new(png))
}

#[tauri::command]
async fn send_image(app: AppHandle) -> Res<()> {
    let core = app.state::<Arc<Core>>().inner().clone();
    let rgb = core.image.lock().unwrap().clone().ok_or("Choose a picture first.")?;
    core.send(&app, c::standby_image(&rgb)).await
}

#[tauri::command]
fn cancel_transfer(core: tauri::State<'_, Arc<Core>>) {
    if let Some(link) = core.link.lock().unwrap().as_ref() {
        link.cancel();
    }
}

#[tauri::command]
fn set_trace_file(app: AppHandle, on: bool) -> Res<Option<String>> {
    let core = app.state::<Arc<Core>>();
    core.set_trace_file(&app, on).map_err(ferr)
}

#[tauri::command]
fn trace_file(core: tauri::State<'_, Arc<Core>>) -> Option<String> {
    core.trace_path.lock().unwrap().as_ref().map(|p| p.display().to_string())
}

/// Hides the window; the tray icon and the clock connection stay.
#[tauri::command]
fn hide_to_tray(app: AppHandle) -> Res<()> {
    app.get_webview_window("main").ok_or("no window")?.hide().map_err(err)
}

/// Closes the app. The exit handler in `main` disconnects from the clock first.
#[tauri::command]
fn quit(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    app.exit(0);
}

fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn add_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open SERPHIX Clock", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "Close the app", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::new()
        .tooltip("SERPHIX Clock")
        .menu(&Menu::with_items(app, &[&open, &exit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => show_window(app),
            "exit" => quit(app.clone()),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        // Starting the app again while it sits in the tray brings its window back. A second
        // copy would fight the first for the clock, which takes one connection at a time.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_window(app)))
        // The X asks whether to close or go to the tray; the UI shows the question.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                show_window(window.app_handle());
                let _ = window.emit("close-requested", ());
            }
        })
        .setup(|app| {
            add_tray(app)?;
            let dir = app.path().app_data_dir()?;
            let core = Arc::new(Core::new(&dir));
            app.manage(core.clone());
            let handle = app.handle().clone();
            let trace_arg = std::env::args().find(|a| a == "--trace" || a.starts_with("--trace="));
            if let Some(arg) = trace_arg {
                let dir = arg.strip_prefix("--trace=").map(std::path::PathBuf::from);
                if let Err(e) = core.start_trace_file(dir) {
                    eprintln!("could not start the trace file: {e:#}");
                }
            }
            let (auto, last) = {
                let s = &core.store.lock().unwrap().state;
                (s.auto_reconnect, s.last_device.clone())
            };
            if let (true, Some(dev)) = (auto, last) {
                core.user_disconnect.store(false, Ordering::SeqCst);
                tauri::async_runtime::spawn(async move {
                    let core = handle.state::<Arc<Core>>().inner().clone();
                    core.reconnect_loop(handle.clone(), dev, true).await;
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            hide_to_tray,
            quit,
            get_state,
            get_status,
            scan,
            connect,
            disconnect,
            set_auto_reconnect,
            set_on_connect,
            sync_time,
            raw_command,
            stopwatch,
            countdown,
            save_alarms,
            save_presets,
            start_workout,
            start_slot,
            save_plan,
            delete_plan,
            move_plan,
            workout_control,
            update_settings,
            send_all_settings,
            record_start,
            record_stop,
            import_voice,
            voice_preview,
            voice_lengths,
            upload_voice,
            play_voice,
            prepare_image,
            send_image,
            cancel_transfer,
            set_trace_file,
            trace_file,
        ])
        .build(tauri::generate_context!())
        .expect("error while starting the SERPHIX Clock app")
        .run(|app, event| {
            // Close the Bluetooth link properly before the process ends. Otherwise Windows can
            // keep it open, and the clock (one connection at a time) stays taken and invisible.
            if let tauri::RunEvent::ExitRequested { api, .. } = event {
                static CLOSING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                if CLOSING.swap(true, Ordering::SeqCst) {
                    return;
                }
                api.prevent_exit();
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let core = app.state::<Arc<Core>>().inner().clone();
                    let _ = tokio::time::timeout(std::time::Duration::from_secs(5), core.shutdown(&app)).await;
                    app.exit(0);
                });
            }
        });
}
