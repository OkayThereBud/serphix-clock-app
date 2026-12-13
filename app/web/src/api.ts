// Typed wrappers around the Tauri commands in src-tauri/src/main.rs.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type ScreenColor = { kind: "rgb"; r: number; g: number; b: number } | { kind: "grey" } | { kind: "gradient" };

export interface Settings {
  screen_brightness: number;
  screen_color: ScreenColor;
  sub_screen_color: ScreenColor;
  voice_value: number;
  voice_tip: number;
  temp_unit: number;
  chime: number[];
  infrared_control: boolean;
  hour_clock: number;
}

/** What to set every time the clock connects. `null` leaves the clock's own value. */
export type OnConnect = { set_time: boolean } & { [K in keyof Settings]: Settings[K] | null };

export interface Alarm {
  switch_alarm_clock: number;
  time: number;
  reminders: [number, number, number, number];
  repeat: number[];
  prompt_tone: string;
}

export interface Tabata {
  exercise_time: number;
  reset_time: number;
  action_num: number;
  exercise_round: number;
  round_interval: number;
  exercise_name: string[];
}
export interface Emom {
  exercise_time: number;
  exercise_round: number;
}
export interface Amrap {
  exercise_time: number;
  exercise_round: number;
  round_interval: number;
}
export interface PlanItem {
  item_name: string;
  item_time: number;
  item_type: number;
}
export interface CustomPlan {
  preparation_time: number;
  exercise_name: string;
  exercise_round: number;
  round_interval: number;
  exercise_item: PlanItem[];
}
export type Plan =
  | ({ kind: "tabata" } & Tabata)
  | ({ kind: "emom" } & Emom)
  | ({ kind: "amrap" } & Amrap)
  | ({ kind: "custom" } & CustomPlan);

export interface Device {
  id: string;
  name: string;
}
export interface State {
  settings: Settings;
  on_connect: OnConnect;
  alarms: Alarm[];
  plans: (Record<string, unknown> | null)[];
  presets: { tabata: Tabata; emom: Emom; amrap: Amrap };
  last_device: Device | null;
  auto_reconnect: boolean;
}
export interface Status {
  state: "idle" | "scanning" | "connecting" | "connected" | "reconnecting";
  device: Device | null;
  message: string | null;
}
export interface Found {
  id: string;
  name: string;
  rssi: number | null;
  is_clock: boolean;
}
export interface TraceEntry {
  time: string;
  dir: "tx" | "rx" | "info" | "error";
  label: string;
  hex: string;
  len: number;
}
export interface Progress {
  label: string;
  sent: number;
  total: number;
  done: boolean;
}

export type RunState = "run" | "pause" | "exit";

const raw = (cmd: string, bytes: Uint8Array, headers: Record<string, string> = {}) =>
  invoke(cmd, bytes, { headers });

export const api = {
  hideToTray: () => invoke<void>("hide_to_tray"),
  quit: () => invoke<void>("quit"),
  getState: () => invoke<State>("get_state"),
  getStatus: () => invoke<Status>("get_status"),
  scan: (all: boolean) => invoke<Found[]>("scan", { all }),
  connect: (id: string, name: string) => invoke<void>("connect", { id, name }),
  disconnect: () => invoke<void>("disconnect"),
  setAutoReconnect: (on: boolean) => invoke<void>("set_auto_reconnect", { on }),
  setOnConnect: (onConnect: OnConnect) => invoke<void>("set_on_connect", { onConnect }),
  syncTime: () => invoke<void>("sync_time"),
  stopwatch: (state: RunState) => invoke<void>("stopwatch", { state }),
  countdown: (state: RunState, hour: number, minute: number, second: number) =>
    invoke<void>("countdown", { state, hour, minute, second }),
  saveAlarms: (alarms: Alarm[]) => invoke<void>("save_alarms", { alarms }),
  savePresets: (presets: State["presets"]) => invoke<void>("save_presets", { presets }),
  startWorkout: (plan: Plan) => invoke<void>("start_workout", { plan }),
  startSlot: (slot: number) => invoke<void>("start_slot", { slot }),
  savePlan: (slot: number | null, plan: Plan) => invoke<number>("save_plan", { slot, plan }),
  deletePlan: (slot: number) => invoke<void>("delete_plan", { slot }),
  movePlan: (slot: number, up: boolean) => invoke<void>("move_plan", { slot, up }),
  workoutControl: (control: "back" | "pause_resume") => invoke<void>("workout_control", { control }),
  updateSettings: (settings: Settings) => invoke<void>("update_settings", { settings }),
  sendAllSettings: () => invoke<void>("send_all_settings"),
  recordStart: () => invoke<void>("record_start"),
  recordStop: (slot: number) => invoke<number>("record_stop", { slot }),
  importVoice: (slot: number, bytes: Uint8Array, ext: string) =>
    raw("import_voice", bytes, { slot: String(slot), ext }) as Promise<number>,
  voicePreview: (slot: number) => invoke<ArrayBuffer>("voice_preview", { slot }),
  voiceLengths: () => invoke<(number | null)[]>("voice_lengths"),
  uploadVoice: (slot: number) => invoke<number>("upload_voice", { slot }),
  playVoice: (slot: number) => invoke<void>("play_voice", { slot }),
  prepareImage: (bytes: Uint8Array) => raw("prepare_image", bytes) as Promise<ArrayBuffer>,
  sendImage: () => invoke<void>("send_image"),
  cancelTransfer: () => invoke<void>("cancel_transfer"),
  setTraceFile: (on: boolean) => invoke<string | null>("set_trace_file", { on }),
  rawJson: (cmd: number, json: string) => invoke<void>("raw_command", { cmd, json }),
  rawHex: (hex: string) => invoke<void>("raw_command", { hex }),
  traceFile: () => invoke<string | null>("trace_file"),
};

export const on = {
  closeRequested: (f: () => void): Promise<UnlistenFn> => listen("close-requested", () => f()),
  state: (f: (s: State) => void): Promise<UnlistenFn> => listen<State>("state", (e) => f(e.payload)),
  status: (f: (s: Status) => void): Promise<UnlistenFn> => listen<Status>("status", (e) => f(e.payload)),
  trace: (f: (t: TraceEntry) => void): Promise<UnlistenFn> => listen<TraceEntry>("trace", (e) => f(e.payload)),
  progress: (f: (p: Progress) => void): Promise<UnlistenFn> => listen<Progress>("progress", (e) => f(e.payload)),
};

/** Splits an MMSS integer (130 = 01:30) into minutes and seconds. */
export const splitMmss = (v: number): [number, number] => [Math.floor(v / 100), v % 100];
export const mmss = (m: number, s: number) => m * 100 + s;
export const fmtMmss = (v: number) => {
  const [m, s] = splitMmss(v);
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
};
