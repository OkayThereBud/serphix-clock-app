//! What the app remembers between runs, and what the clock last told us.
//! Defaults come from the app's `assets/cfg/debug.cfg`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::commands::{self as c, chime_hours, Alarm, Amrap, Emom, Plan, ScreenColor, Tabata};
use crate::protocol::Transmission;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub screen_brightness: u8,
    pub screen_color: ScreenColor,
    pub sub_screen_color: ScreenColor,
    pub voice_value: u8,
    /// 1 = male, 2 = female, 3 = deep.
    pub voice_tip: u8,
    /// 1 = °C, 2 = °F.
    pub temp_unit: u8,
    /// Hours 0–23 that chime.
    pub chime: Vec<u8>,
    pub infrared_control: bool,
    /// 12 or 24.
    pub hour_clock: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            screen_brightness: 2,
            screen_color: ScreenColor::Rgb { r: 255, g: 0, b: 0 },
            sub_screen_color: ScreenColor::Rgb { r: 0, g: 255, b: 0 },
            voice_value: 2,
            voice_tip: 2,
            temp_unit: 1,
            chime: chime_hours(&[800, 2000]),
            infrared_control: false,
            hour_clock: 24,
        }
    }
}

impl Settings {
    /// Applies a `0x40` dump: `{"setting":{...}}`. Fields that are missing are left alone.
    pub fn apply(&mut self, v: &Value) {
        let s = v.get("setting").unwrap_or(v);
        let num = |k: &str| s.get(k).and_then(Value::as_u64);
        let color = |k: &str| {
            s.get(k).and_then(Value::as_array).map(|a| {
                let v: Vec<u16> = a.iter().map(|x| x.as_u64().unwrap_or(0) as u16).collect();
                ScreenColor::from_wire(&v)
            })
        };
        if let Some(n) = num("screen_brightness") {
            self.screen_brightness = n.min(5) as u8;
        }
        if let Some(c) = color("screen_color") {
            self.screen_color = c;
        }
        if let Some(c) = color("sub_screen_color") {
            self.sub_screen_color = c;
        }
        if let Some(n) = num("voice_value") {
            self.voice_value = n.min(5) as u8;
        }
        if let Some(n) = num("voice_tip") {
            self.voice_tip = n as u8;
        }
        if let Some(n) = num("temp_unit") {
            self.temp_unit = n as u8;
        }
        if let Some(a) = s.get("chime").and_then(Value::as_array) {
            let wire: Vec<u32> = a.iter().filter_map(Value::as_u64).map(|x| x as u32).collect();
            self.chime = chime_hours(&wire);
        }
        if let Some(n) = num("infrared_control") {
            self.infrared_control = n != 0;
        }
        if let Some(n) = num("hour_clock") {
            self.hour_clock = if n == 12 { 12 } else { 24 };
        }
    }
}

/// What the user wants set every time the clock connects. `None` leaves the clock's own value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OnConnect {
    pub set_time: bool,
    pub screen_brightness: Option<u8>,
    pub screen_color: Option<ScreenColor>,
    pub sub_screen_color: Option<ScreenColor>,
    pub hour_clock: Option<u8>,
    pub temp_unit: Option<u8>,
    pub voice_value: Option<u8>,
    pub voice_tip: Option<u8>,
    pub infrared_control: Option<bool>,
    pub chime: Option<Vec<u8>>,
}

impl Default for OnConnect {
    /// Only the time, like the phone app.
    fn default() -> Self {
        OnConnect {
            set_time: true,
            screen_brightness: None,
            screen_color: None,
            sub_screen_color: None,
            hour_clock: None,
            temp_unit: None,
            voice_value: None,
            voice_tip: None,
            infrared_control: None,
            chime: None,
        }
    }
}

impl OnConnect {
    /// One command per setting that is switched on. The time is not here: it goes out earlier,
    /// before the clock reports its settings.
    pub fn commands(&self) -> Vec<Transmission> {
        [
            self.screen_brightness.map(c::brightness),
            self.screen_color.map(c::screen_color),
            self.sub_screen_color.map(c::sub_screen_color),
            self.hour_clock.map(|h| c::hour_clock(h == 12)),
            self.temp_unit.map(c::temp_unit),
            self.voice_value.map(c::voice_volume),
            self.voice_tip.map(c::voice_type),
            self.infrared_control.map(c::infrared),
            self.chime.as_deref().map(c::chime),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Copies the switched-on values into `s`, to match the clock after [`OnConnect::commands`].
    pub fn apply(&self, s: &mut Settings) {
        fn set<T: Clone>(to: &mut T, from: &Option<T>) {
            if let Some(v) = from {
                *to = v.clone();
            }
        }
        set(&mut s.screen_brightness, &self.screen_brightness);
        set(&mut s.screen_color, &self.screen_color);
        set(&mut s.sub_screen_color, &self.sub_screen_color);
        set(&mut s.hour_clock, &self.hour_clock);
        set(&mut s.temp_unit, &self.temp_unit);
        set(&mut s.voice_value, &self.voice_value);
        set(&mut s.voice_tip, &self.voice_tip);
        set(&mut s.infrared_control, &self.infrared_control);
        set(&mut s.chime, &self.chime);
    }
}

/// Last values used on the Tabata / EMOM / AMRAP screens (`0x4A` fills them in).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Presets {
    pub tabata: Tabata,
    pub emom: Emom,
    pub amrap: Amrap,
}

impl Default for Presets {
    fn default() -> Self {
        Presets {
            tabata: Tabata {
                exercise_time: 20,
                reset_time: 10,
                action_num: 2,
                exercise_round: 1,
                round_interval: 10,
                exercise_name: vec!["Action1".into(), "Action2".into()],
            },
            emom: Emom { exercise_time: 20, exercise_round: 10 },
            amrap: Amrap { exercise_time: 20, exercise_round: 10, round_interval: 10 },
        }
    }
}

impl Presets {
    /// Applies a `0x4A` message: `{"serfix":{"tabata":{..},"emom":{..},"amrap":{..}}}`.
    pub fn apply(&mut self, v: &Value) {
        let s = v.get("serfix").unwrap_or(v);
        let as_plan = |k: &str, switch: &str| {
            s.get(k).and_then(|o| {
                let mut o = o.clone();
                o.as_object_mut()?.entry(switch).or_insert(json!(0));
                Plan::from_slot_body(&o)
            })
        };
        if let Some(Plan::Tabata(t)) = as_plan("tabata", "tabata_switch") {
            self.tabata = t;
        }
        if let Some(Plan::Emom(e)) = as_plan("emom", "emom_switch") {
            self.emom = e;
        }
        if let Some(Plan::Amrap(a)) = as_plan("amrap", "amrap_switch") {
            self.amrap = a;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub settings: Settings,
    pub on_connect: OnConnect,
    /// Every alarm, including the disabled ones the clock never sees.
    pub alarms: Vec<Alarm>,
    /// Plan slots 1–9 as the clock stores them (the JSON body of each slot).
    pub plans: [Option<Value>; 9],
    pub presets: Presets,
    pub last_device: Option<Device>,
    pub auto_reconnect: bool,
}

impl Default for State {
    fn default() -> Self {
        State {
            settings: Settings::default(),
            on_connect: OnConnect::default(),
            alarms: Vec::new(),
            plans: Default::default(),
            presets: Presets::default(),
            last_device: None,
            auto_reconnect: true,
        }
    }
}

/// Reads a plan slot body, which the clock may send as an object or as a JSON string.
pub fn plan_from_message(body: &Value) -> Option<Value> {
    let list = body.pointer("/serfix/exercise_plan").or_else(|| body.get("exercise_plan"));
    let item = match list {
        Some(Value::Array(a)) => a.first()?.clone(),
        Some(v) => v.clone(),
        None => body.clone(),
    };
    let item = match item {
        Value::String(s) => serde_json::from_str(&s).ok()?,
        v => v,
    };
    match &item {
        Value::Object(o) if !o.is_empty() => Some(item),
        _ => None,
    }
}

impl State {
    /// Called on connect, like the app: the clock is the source of truth for plans.
    pub fn forget_device_lists(&mut self) {
        self.plans = Default::default();
    }

    /// Applies a `0x41` alarm list. Local disabled alarms are kept; the enabled ones are replaced.
    pub fn apply_alarms(&mut self, v: &Value) {
        let list = v.pointer("/timer/alarm_clock").or_else(|| v.get("alarm_clock"));
        let Some(Value::Array(items)) = list else { return };
        let from_clock: Vec<Alarm> = items.iter().filter_map(|a| serde_json::from_value(a.clone()).ok()).collect();
        self.alarms.retain(|a| a.switch_alarm_clock == 0 && !from_clock.iter().any(|c| same_alarm(a, c)));
        self.alarms.extend(from_clock);
    }

    pub fn apply_plan(&mut self, slot: u8, body: &Value) {
        if (1..=9).contains(&slot) {
            self.plans[slot as usize - 1] = plan_from_message(body);
        }
    }
}

fn same_alarm(a: &Alarm, b: &Alarm) -> bool {
    a.time == b.time && a.reminders == b.reminders && a.repeat == b.repeat && a.prompt_tone == b.prompt_tone
}

/// The state file.
pub struct Store {
    path: PathBuf,
    pub state: State,
}

impl Store {
    /// Loads `dir/state.json`, or starts fresh if it is missing or unreadable.
    pub fn open(dir: &Path) -> Store {
        let path = dir.join("state.json");
        let state = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Store { path, state }
    }

    pub fn save(&self) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("could not create {}", dir.display()))?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&self.state)?).context("could not write the state file")?;
        std::fs::rename(&tmp, &self.path).context("could not replace the state file")?;
        Ok(())
    }
}
