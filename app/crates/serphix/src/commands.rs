//! One builder per command the Android app sends. Key order matches the app.

use chrono::{Datelike, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::protocol::{binary_upload, cmd, json_command, raw_stream, Transmission};

/// Stopwatch and countdown states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    /// Start or resume.
    Run,
    /// Pause.
    Pause,
    /// Stop and leave the screen.
    Exit,
}

impl RunState {
    fn code(self) -> u8 {
        match self {
            RunState::Run => 1,
            RunState::Pause => 2,
            RunState::Exit => 0,
        }
    }
}

pub fn stopwatch(state: RunState) -> Transmission {
    json_command(cmd::STOPWATCH, format!("stopwatch {state:?}"), &json!({ "stopwatch": state.code() }))
}

pub fn countdown(state: RunState, hour: u32, minute: u32, second: u32) -> Transmission {
    json_command(
        cmd::COUNTDOWN,
        format!("countdown {state:?} {hour:02}:{minute:02}:{second:02}"),
        &json!({ "count_down": {
            "switch_count_down": state.code(), "hour": hour, "minute": minute, "second": second
        }}),
    )
}

/// `week`: Sunday = 0 … Saturday = 6.
pub fn set_time(now: NaiveDateTime) -> Transmission {
    json_command(
        cmd::SET_TIME,
        format!("set time {now}"),
        &json!({ "settime": {
            "year": now.year(), "month": now.month(), "day": now.day(),
            "hour": now.hour(), "minute": now.minute(), "second": now.second(),
            "week": now.weekday().num_days_from_sunday()
        }}),
    )
}

/// An alarm as the clock stores it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alarm {
    pub switch_alarm_clock: u8,
    /// HHMM, e.g. 07:30 → 730.
    pub time: u32,
    /// `[year/100, year%100, month, day]` for a one-off alarm, or zeros.
    pub reminders: [u32; 4],
    /// 1 = Mon … 6 = Sat, 7 = Sun, 8 = every day.
    pub repeat: Vec<u8>,
    /// Wire tone name, see [`Tone`].
    pub prompt_tone: String,
}

/// Alarm tones as the app labels them, and the names it puts on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tone {
    Beep,
    Vibration,
    Nature,
    Recording,
}

impl Tone {
    pub fn wire(self) -> &'static str {
        match self {
            Tone::Beep => "Bright",
            Tone::Vibration => "Beep",
            Tone::Nature => "Brisk",
            Tone::Recording => "Deep",
        }
    }

    pub fn from_wire(s: &str) -> Tone {
        match s {
            "Bright" => Tone::Beep,
            "Beep" => Tone::Vibration,
            "Brisk" => Tone::Nature,
            _ => Tone::Recording,
        }
    }
}

/// Day order the app uses when building `repeat`: Sun, Mon … Sat, Every.
pub fn repeat_in_app_order(days: &[u8]) -> Vec<u8> {
    [7u8, 1, 2, 3, 4, 5, 6, 8].into_iter().filter(|d| days.contains(d)).collect()
}

/// Sends the alarm list. Only enabled alarms go to the clock, as in the app.
pub fn alarms(list: &[Alarm]) -> Transmission {
    let enabled: Vec<&Alarm> = list.iter().filter(|a| a.switch_alarm_clock != 0).collect();
    json_command(cmd::ALARMS, format!("alarms ({} on)", enabled.len()), &json!({ "alarm_clock": enabled }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tabata {
    /// MMSS
    pub exercise_time: u32,
    /// MMSS (the app's spelling)
    pub reset_time: u32,
    pub action_num: u32,
    pub exercise_round: u32,
    /// MMSS
    pub round_interval: u32,
    pub exercise_name: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Emom {
    pub exercise_time: u32,
    pub exercise_round: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Amrap {
    pub exercise_time: u32,
    pub exercise_round: u32,
    pub round_interval: u32,
}

fn tabata_body(t: &Tabata, switch: u8) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("tabata_switch".into(), switch.into());
    m.insert("exercise_time".into(), t.exercise_time.into());
    m.insert("reset_time".into(), t.reset_time.into());
    m.insert("action_num".into(), t.action_num.into());
    m.insert("exercise_round".into(), t.exercise_round.into());
    m.insert("round_interval".into(), t.round_interval.into());
    m.insert("exercise_name".into(), json!(t.exercise_name));
    m
}

fn emom_body(e: &Emom, switch: u8) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("emom_switch".into(), switch.into());
    m.insert("exercise_time".into(), e.exercise_time.into());
    m.insert("exercise_round".into(), e.exercise_round.into());
    m
}

fn amrap_body(a: &Amrap, switch: u8) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("amrap_switch".into(), switch.into());
    m.insert("exercise_time".into(), a.exercise_time.into());
    m.insert("exercise_round".into(), a.exercise_round.into());
    m.insert("round_interval".into(), a.round_interval.into());
    m
}

pub fn start_tabata(t: &Tabata) -> Transmission {
    json_command(cmd::TABATA, "start Tabata", &json!({ "tabata": tabata_body(t, 1) }))
}

pub fn start_emom(e: &Emom) -> Transmission {
    json_command(cmd::EMOM, "start EMOM", &json!({ "emom": emom_body(e, 1) }))
}

pub fn start_amrap(a: &Amrap) -> Transmission {
    json_command(cmd::AMRAP, "start AMRAP", &json!({ "amrap": amrap_body(a, 1) }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanItem {
    pub item_name: String,
    /// MMSS
    pub item_time: u32,
    /// 1 = exercise, 2 = rest.
    pub item_type: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomPlan {
    /// 10 = 10 s preparation, 0 = none.
    pub preparation_time: u32,
    pub exercise_name: String,
    pub exercise_round: u32,
    /// MMSS
    pub round_interval: u32,
    pub exercise_item: Vec<PlanItem>,
}

fn custom_body(p: &CustomPlan, slot: Option<u8>) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("preparation_time".into(), p.preparation_time.into());
    if let Some(n) = slot {
        m.insert("exercise_num".into(), n.into());
    }
    let name = if p.exercise_name.trim().is_empty() { "Custom Mode" } else { p.exercise_name.as_str() };
    m.insert("exercise_name".into(), name.into());
    m.insert("exercise_round".into(), p.exercise_round.into());
    m.insert("round_interval".into(), p.round_interval.into());
    m.insert("exercise_item".into(), json!(p.exercise_item));
    m
}

/// Starts a custom plan right away (`exercise_plan00`).
pub fn start_custom(p: &CustomPlan) -> Transmission {
    json_command(cmd::START_PLAN, format!("start plan \"{}\"", p.exercise_name), &json!({ "exercise_plan00": custom_body(p, None) }))
}

/// Anything that can be stored in one of the clock's nine plan slots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Plan {
    Tabata(Tabata),
    Emom(Emom),
    Amrap(Amrap),
    Custom(CustomPlan),
}

impl Plan {
    /// The JSON stored in slot `slot` (1–9), as the app saves it.
    pub fn slot_body(&self, slot: u8) -> Value {
        let mut m = match self {
            Plan::Tabata(t) => tabata_body(t, 0),
            Plan::Emom(e) => emom_body(e, 0),
            Plan::Amrap(a) => amrap_body(a, 0),
            Plan::Custom(c) => return Value::Object(custom_body(c, Some(slot))),
        };
        m.insert("exercise_num".into(), slot.into());
        Value::Object(m)
    }

    /// Reads a plan back from what the clock reports for a slot.
    pub fn from_slot_body(v: &Value) -> Option<Plan> {
        let o = v.as_object()?;
        let u = |k: &str| o.get(k).and_then(Value::as_u64).unwrap_or(0) as u32;
        if o.contains_key("tabata_switch") {
            let names = o.get("exercise_name").and_then(Value::as_array).map(|a| {
                a.iter().map(|n| n.as_str().unwrap_or_default().to_string()).collect()
            });
            return Some(Plan::Tabata(Tabata {
                exercise_time: u("exercise_time"),
                reset_time: u("reset_time"),
                action_num: u("action_num"),
                exercise_round: u("exercise_round"),
                round_interval: u("round_interval"),
                exercise_name: names.unwrap_or_default(),
            }));
        }
        if o.contains_key("emom_switch") {
            return Some(Plan::Emom(Emom { exercise_time: u("exercise_time"), exercise_round: u("exercise_round") }));
        }
        if o.contains_key("amrap_switch") {
            return Some(Plan::Amrap(Amrap {
                exercise_time: u("exercise_time"),
                exercise_round: u("exercise_round"),
                round_interval: u("round_interval"),
            }));
        }
        if let Some(items) = o.get("exercise_item").and_then(Value::as_array) {
            return Some(Plan::Custom(CustomPlan {
                preparation_time: u("preparation_time"),
                exercise_name: o.get("exercise_name").and_then(Value::as_str).unwrap_or("Custom Mode").to_string(),
                exercise_round: u("exercise_round"),
                round_interval: u("round_interval"),
                exercise_item: items.iter().filter_map(|i| serde_json::from_value(i.clone()).ok()).collect(),
            }));
        }
        None
    }

    /// Command that starts this plan now.
    pub fn start(&self) -> Transmission {
        match self {
            Plan::Tabata(t) => start_tabata(t),
            Plan::Emom(e) => start_emom(e),
            Plan::Amrap(a) => start_amrap(a),
            Plan::Custom(c) => start_custom(c),
        }
    }
}

/// Saves a plan to slot 1–9: `{"exercise_plan0N":{...}}`.
pub fn save_plan(slot: u8, plan: &Plan) -> Transmission {
    assert!((1..=9).contains(&slot), "plan slots are 1–9");
    let mut m = Map::new();
    m.insert(format!("exercise_plan0{slot}"), plan.slot_body(slot));
    json_command(cmd::SAVE_PLAN, format!("save plan to slot {slot}"), &Value::Object(m))
}

/// Replaces the whole slot list. Each plan is sent as a JSON *string*; empty slots are `"{}"`.
pub fn reorder_plans(slots: &[Option<Value>; 9]) -> Transmission {
    let list: Vec<String> = slots
        .iter()
        .map(|s| s.as_ref().map(|v| v.to_string()).unwrap_or_else(|| "{}".to_string()))
        .collect();
    json_command(cmd::SAVE_PLAN, "reorder plans", &json!({ "exercise_plan": list }))
}

pub fn delete_plan(slot: u8) -> Transmission {
    json_command(cmd::DELETE_PLAN, format!("delete plan slot {slot}"), &json!({ "exercise_num": slot }))
}

/// Controls a running workout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkoutControl {
    Back,
    PauseResume,
}

pub fn workout_control(c: WorkoutControl) -> Transmission {
    let code = match c {
        WorkoutControl::Back => 1,
        WorkoutControl::PauseResume => 2,
    };
    json_command(cmd::WORKOUT_CONTROL, format!("workout {c:?}"), &json!({ "all_back": code }))
}

pub fn brightness(level: u8) -> Transmission {
    json_command(cmd::BRIGHTNESS, format!("brightness {level}"), &json!({ "screen_brightness": level.min(5) }))
}

/// Screen colours: `[r,g,b]` 0–255, or all 256 for grey, all 257 for gradient.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScreenColor {
    Rgb { r: u8, g: u8, b: u8 },
    Grey,
    Gradient,
}

impl ScreenColor {
    pub fn wire(self) -> [u16; 3] {
        match self {
            ScreenColor::Rgb { r, g, b } => [r as u16, g as u16, b as u16],
            ScreenColor::Grey => [256; 3],
            ScreenColor::Gradient => [257; 3],
        }
    }

    pub fn from_wire(v: &[u16]) -> ScreenColor {
        match v {
            [256, ..] => ScreenColor::Grey,
            [257, ..] => ScreenColor::Gradient,
            [r, g, b, ..] => ScreenColor::Rgb { r: *r as u8, g: *g as u8, b: *b as u8 },
            _ => ScreenColor::Rgb { r: 255, g: 0, b: 0 },
        }
    }
}

pub fn screen_color(c: ScreenColor) -> Transmission {
    json_command(cmd::SCREEN_COLOR, format!("main colour {c:?}"), &json!({ "screen_color": c.wire() }))
}

pub fn sub_screen_color(c: ScreenColor) -> Transmission {
    json_command(cmd::SUB_SCREEN_COLOR, format!("sub colour {c:?}"), &json!({ "sub_screen_color": c.wire() }))
}

pub fn voice_volume(level: u8) -> Transmission {
    json_command(cmd::VOICE_VOLUME, format!("voice volume {level}"), &json!({ "voice_value": level.min(5) }))
}

/// 1 = male, 2 = female, 3 = deep.
pub fn voice_type(kind: u8) -> Transmission {
    json_command(cmd::VOICE_TYPE, format!("voice type {kind}"), &json!({ "voice_tip": kind }))
}

/// 1 = °C, 2 = °F.
pub fn temp_unit(unit: u8) -> Transmission {
    json_command(cmd::TEMP_UNIT, format!("temperature unit {unit}"), &json!({ "temp_unit": unit }))
}

/// Hours 0–23 that should chime; the wire value is `(h+1)*100`.
pub fn chime(hours: &[u8]) -> Transmission {
    let mut sorted: Vec<u8> = hours.iter().copied().filter(|h| *h < 24).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let wire: Vec<u32> = sorted.iter().map(|h| (*h as u32 + 1) * 100).collect();
    json_command(cmd::CHIME, format!("chime {} hours", wire.len()), &json!({ "chime": wire }))
}

/// Chime wire values back to hours 0–23.
pub fn chime_hours(wire: &[u32]) -> Vec<u8> {
    wire.iter().filter(|v| (100..=2400).contains(*v)).map(|v| (v / 100 - 1) as u8).collect()
}

pub fn infrared(on: bool) -> Transmission {
    json_command(cmd::INFRARED, format!("IR remote {on}"), &json!({ "infrared_control": on as u8 }))
}

pub fn hour_clock(twelve: bool) -> Transmission {
    let v = if twelve { 12 } else { 24 };
    json_command(cmd::HOUR_CLOCK, format!("{v}-hour clock"), &json!({ "hour_clock": v }))
}

/// Uploads an MP3 to voice slot 1–3.
pub fn upload_voice(slot: u8, mp3: &[u8]) -> Transmission {
    assert!((1..=3).contains(&slot), "voice slots are 1–3");
    binary_upload(cmd::VOICE_UPLOAD_1 + slot - 1, format!("upload voice {slot} ({} bytes)", mp3.len()), mp3)
}

/// Plays voice slot 1–3 on the clock.
pub fn play_voice(slot: u8) -> Transmission {
    assert!((1..=3).contains(&slot), "voice slots are 1–3");
    json_command(cmd::VOICE_PLAY_1 + slot - 1, format!("play voice {slot}"), &json!({ "play": 1 }))
}

/// Sends a 320×480 RGB565 big-endian standby image (307,200 bytes).
pub fn standby_image(rgb565_be: &[u8]) -> Transmission {
    raw_stream(cmd::STANDBY_IMAGE, "standby image", rgb565_be)
}
