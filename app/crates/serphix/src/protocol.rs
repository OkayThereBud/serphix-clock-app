//! Wire format of the SERPHIX clock, as used by the `com.bml.Beta` Android app.
//! See `docs/protocol.md` for the full description.

use std::time::Duration;

use serde_json::Value;

/// First byte of every frame in both directions.
pub const HEADER: u8 = 0x7F;
/// Largest write the app ever makes (no MTU negotiation).
pub const CHUNK: usize = 20;
/// Pause the app makes between 20-byte writes.
pub const CHUNK_GAP: Duration = Duration::from_millis(20);
/// Largest JSON body a two-byte, 7-bit length field can describe.
pub const MAX_JSON: usize = 128 * 128 - 1;

/// Command bytes (app → clock).
pub mod cmd {
    pub const STOPWATCH: u8 = 0x01;
    pub const COUNTDOWN: u8 = 0x02;
    pub const ALARMS: u8 = 0x03;
    pub const SET_TIME: u8 = 0x04;
    pub const TABATA: u8 = 0x11;
    pub const EMOM: u8 = 0x12;
    pub const AMRAP: u8 = 0x13;
    pub const SAVE_PLAN: u8 = 0x14;
    pub const START_PLAN: u8 = 0x15;
    pub const BRIGHTNESS: u8 = 0x22;
    pub const SCREEN_COLOR: u8 = 0x23;
    pub const STANDBY_IMAGE: u8 = 0x24;
    pub const VOICE_VOLUME: u8 = 0x26;
    pub const VOICE_TYPE: u8 = 0x27;
    pub const TEMP_UNIT: u8 = 0x28;
    pub const CHIME: u8 = 0x29;
    pub const INFRARED: u8 = 0x2B;
    pub const SUB_SCREEN_COLOR: u8 = 0x2D;
    pub const HOUR_CLOCK: u8 = 0x2F;
    pub const VOICE_UPLOAD_1: u8 = 0x31;
    pub const VOICE_PLAY_1: u8 = 0x36;
    pub const WORKOUT_CONTROL: u8 = 0x3A;
    pub const DELETE_PLAN: u8 = 0x4C;

    /// Codes in the app's command table that no screen sends. Meanings are guesses from the
    /// order of `debug.cfg`'s setting keys; they are only reachable from the raw command panel.
    pub const UNUSED: [(u8, &str); 7] = [
        (0x21, "bluetoohspeaker?"),
        (0x25, "standby_page_text?"),
        (0x2A, "dst?"),
        (0x2C, "voice_control?"),
        (0x2E, "chime_switch?"),
        (0x35, "unknown (between voice upload and play)"),
        (0x39, "unknown (next to workout control)"),
    ];
}

/// One BLE write followed by a pause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Write {
    pub data: Vec<u8>,
    pub pause_after: Duration,
}

/// Everything needed to send one command: the exact sequence of writes the app makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transmission {
    pub cmd: u8,
    pub label: String,
    pub writes: Vec<Write>,
}

impl Transmission {
    /// The bytes of the frame without the leading empty write, for logs and tests.
    pub fn frame(&self) -> Vec<u8> {
        self.writes.iter().flat_map(|w| w.data.iter().copied()).collect()
    }

    /// Total time the pauses add up to.
    pub fn duration(&self) -> Duration {
        self.writes.iter().map(|w| w.pause_after).sum()
    }
}

fn chunked(data: &[u8], out: &mut Vec<Write>) {
    for chunk in data.chunks(CHUNK) {
        out.push(Write { data: chunk.to_vec(), pause_after: CHUNK_GAP });
    }
}

fn empty(pause: Duration) -> Write {
    Write { data: Vec::new(), pause_after: pause }
}

/// `0x7F CMD LEN/128 LEN%128 JSON`: the app's `BluetoothLib.f()` / `d()`.
pub fn json_frame(cmd: u8, body: &Value) -> Vec<u8> {
    let json = serde_json::to_vec(body).expect("JSON values always serialise");
    assert!(json.len() <= MAX_JSON, "JSON body of {} bytes is too long for the clock", json.len());
    let mut frame = vec![HEADER, cmd, (json.len() / 128) as u8, (json.len() % 128) as u8];
    frame.extend_from_slice(&json);
    frame
}

/// A JSON command: empty write, 20 ms, then the frame in 20-byte chunks.
pub fn json_command(cmd: u8, label: impl Into<String>, body: &Value) -> Transmission {
    let mut writes = vec![empty(CHUNK_GAP)];
    chunked(&json_frame(cmd, body), &mut writes);
    Transmission { cmd, label: label.into(), writes }
}

/// Arbitrary bytes sent exactly as given, with the app's pacing (empty write, 20-byte chunks).
/// For probing the clock from the raw command panel; `data` should start with `0x7F CMD`.
pub fn raw_bytes(label: impl Into<String>, data: &[u8]) -> Transmission {
    let mut writes = vec![empty(CHUNK_GAP)];
    chunked(data, &mut writes);
    Transmission { cmd: data.get(1).copied().unwrap_or(0), label: label.into(), writes }
}

/// The length field for binary uploads: four base-128 digits, most significant first.
pub fn length_digits(len: usize) -> [u8; 4] {
    assert!(len < 128usize.pow(4), "upload of {len} bytes is too large");
    [(len >> 21) as u8 & 0x7F, (len >> 14) as u8 & 0x7F, (len >> 7) as u8 & 0x7F, len as u8 & 0x7F]
}

/// A binary upload (voice recordings): empty write, the 6-byte header on its own, then the data.
/// The app's `BluetoothLib.e()`.
pub fn binary_upload(cmd: u8, label: impl Into<String>, data: &[u8]) -> Transmission {
    let mut header = vec![HEADER, cmd];
    header.extend_from_slice(&length_digits(data.len()));
    let mut writes = vec![empty(Duration::from_millis(1)), Write { data: header, pause_after: Duration::from_millis(1) }];
    chunked(data, &mut writes);
    Transmission { cmd, label: label.into(), writes }
}

/// The standby image: `0x7F 0x24` then the raw pixels with no length, all in one chunked stream.
pub fn raw_stream(cmd: u8, label: impl Into<String>, data: &[u8]) -> Transmission {
    let mut stream = vec![HEADER, cmd];
    stream.extend_from_slice(data);
    let mut writes = vec![empty(Duration::from_millis(1))];
    chunked(&stream, &mut writes);
    Transmission { cmd, label: label.into(), writes }
}

/// What the clock sent us, once a notification frame is complete.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    /// `0x40`: `{"setting":{...}}`
    Settings(Value),
    /// `0x41`: `{"timer":{"alarm_clock":[...]}}`
    Alarms(Value),
    /// `0x42`–`0x49`, `0x4B`: `{"serfix":{"exercise_plan":[plan]}}` for slot 1–9.
    Plan { slot: u8, body: Value },
    /// `0x4A`: `{"serfix":{"tabata":{..},"emom":{..},"amrap":{..}}}`
    Presets(Value),
    /// `0x50`: the clock wants the app to disconnect.
    DisconnectRequest,
    /// A complete frame whose JSON did not parse, or an unknown type.
    Unparsed { kind: u8, text: String },
}

fn plan_slot(kind: u8) -> Option<u8> {
    match kind {
        0x42..=0x49 => Some(kind - 0x41),
        0x4B => Some(9),
        _ => None,
    }
}

/// Rebuilds clock→app frames from notifications, as the phone app does.
#[derive(Debug, Default)]
pub struct Reassembler {
    kind: u8,
    expected: usize,
    body: Vec<u8>,
    active: bool,
}

impl Reassembler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed one notification. Returns a message when a frame completes.
    pub fn push(&mut self, data: &[u8]) -> Option<Incoming> {
        if self.active {
            self.body.extend_from_slice(data);
            return self.finish_if_complete();
        }
        if data.len() < 2 || data[0] != HEADER {
            return None;
        }
        let kind = data[1];
        if kind == 0x50 {
            return Some(Incoming::DisconnectRequest);
        }
        if !(0x40..=0x4B).contains(&kind) || data.len() < 4 {
            return None;
        }
        self.kind = kind;
        self.expected = data[2] as usize * 128 + data[3] as usize;
        self.body = data[4..].to_vec();
        self.active = true;
        self.finish_if_complete()
    }

    fn finish_if_complete(&mut self) -> Option<Incoming> {
        if self.body.len() < self.expected {
            return None;
        }
        // The app drops a frame that overruns its length. Take the declared length and move on.
        self.active = false;
        let body = std::mem::take(&mut self.body);
        let text = String::from_utf8_lossy(&body[..self.expected]).into_owned();
        let kind = self.kind;
        let Ok(json) = serde_json::from_str::<Value>(&text) else {
            return Some(Incoming::Unparsed { kind, text });
        };
        Some(match kind {
            0x40 => Incoming::Settings(json),
            0x41 => Incoming::Alarms(json),
            0x4A => Incoming::Presets(json),
            k => match plan_slot(k) {
                Some(slot) => Incoming::Plan { slot, body: json },
                None => Incoming::Unparsed { kind, text },
            },
        })
    }
}

/// `"mm:ss"` as the app sends it: the digits with the colon removed, read as an integer.
pub fn mmss(minutes: u32, seconds: u32) -> u32 {
    minutes * 100 + seconds
}

/// Splits an MMSS integer back into minutes and seconds.
pub fn split_mmss(v: u32) -> (u32, u32) {
    (v / 100, v % 100)
}

/// Lower-case hex with spaces, for traces.
pub fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}
