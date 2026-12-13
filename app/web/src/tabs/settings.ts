import { api, type OnConnect, type ScreenColor, type Settings } from "../api";
import { act, app, card, clear, field, h, readFile, toast } from "../ui";
import type { Tab } from "../main";

// Colour presets offered by the phone app's picker.
const SWATCHES: [number, number, number][] = [
  [255, 0, 0],
  [255, 128, 0],
  [255, 255, 0],
  [0, 255, 0],
  [0, 255, 255],
  [0, 0, 255],
  [255, 0, 255],
  [255, 255, 255],
];

const hex2 = (n: number) => n.toString(16).padStart(2, "0");
const toHex = (c: ScreenColor) => (c.kind === "rgb" ? `#${hex2(c.r)}${hex2(c.g)}${hex2(c.b)}` : "#ffffff");
const same = (a: ScreenColor, b: ScreenColor) => JSON.stringify(a) === JSON.stringify(b);

function colorPicker(current: ScreenColor, set: (c: ScreenColor) => void) {
  const pick = h("input", {
    type: "color",
    value: toHex(current),
    onchange: (e: Event) => {
      const v = (e.target as HTMLInputElement).value;
      set({ kind: "rgb", r: parseInt(v.slice(1, 3), 16), g: parseInt(v.slice(3, 5), 16), b: parseInt(v.slice(5, 7), 16) });
    },
  });
  return h(
    "div",
    { class: "swatches" },
    ...SWATCHES.map(([r, g, b]) => {
      const c: ScreenColor = { kind: "rgb", r, g, b };
      return h("button", { class: `swatch ${same(c, current) ? "on" : ""}`, style: `background: rgb(${r},${g},${b})`, title: `RGB ${r}, ${g}, ${b}`, onclick: () => set(c) });
    }),
    h("button", { class: `swatch grey ${current.kind === "grey" ? "on" : ""}`, title: "Grey", onclick: () => set({ kind: "grey" }) }),
    h("button", { class: `swatch gradient ${current.kind === "gradient" ? "on" : ""}`, title: "Gradient", onclick: () => set({ kind: "gradient" }) }),
    h("label", { class: "swatch custom", title: "Any colour" }, pick),
  );
}

function segmented<T extends string | number>(value: T, options: [T, string][], set: (v: T) => void) {
  return h("div", { class: "segmented" }, ...options.map(([v, l]) => h("button", { class: v === value ? "on" : "", onclick: () => set(v) }, l)));
}

function slider(value: number, set: (v: number) => void) {
  const out = h("span", { class: "slider-val" }, String(value));
  const input = h("input", {
    type: "range",
    min: 0,
    max: 5,
    step: 1,
    value: String(value),
    oninput: (e: Event) => (out.textContent = (e.target as HTMLInputElement).value),
    onchange: (e: Event) => set(Number((e.target as HTMLInputElement).value)),
  });
  return h("div", { class: "slider" }, input, out);
}

const toggle = (on: boolean, set: (on: boolean) => void, label?: string) =>
  h(
    "label",
    { class: "switch" },
    h("input", { type: "checkbox", checked: on, "aria-label": label, onchange: (e: Event) => set((e.target as HTMLInputElement).checked) }),
    h("span", {}),
  );

// One control per setting, shared by the live settings and the on-connect card.
type Control<T> = (value: T, set: (v: T) => void) => HTMLElement;
const clockFormat: Control<number> = (v, set) => segmented(v, [[24, "24 hour"], [12, "12 hour"]], set);
const tempUnit: Control<number> = (v, set) => segmented(v, [[1, "°C"], [2, "°F"]], set);
const voiceType: Control<number> = (v, set) => segmented(v, [[1, "Male"], [2, "Female"], [3, "Deep"]], set);
const hourPicker: Control<number[]> = (hours, set) => {
  const on = new Set(hours);
  const flip = (hr: number) => {
    const next = new Set(on);
    next.has(hr) ? next.delete(hr) : next.add(hr);
    set([...next].sort((a, b) => a - b));
  };
  return h(
    "div",
    {},
    h(
      "div",
      { class: "hours" },
      ...Array.from({ length: 24 }, (_, hr) =>
        h("button", { class: `chip ${on.has(hr) ? "on" : ""}`, onclick: () => flip(hr) }, `${String(hr).padStart(2, "0")}:00`),
      ),
    ),
    h(
      "div",
      { class: "row" },
      h("button", { onclick: () => set(Array.from({ length: 24 }, (_, i) => i)) }, "All"),
      h("button", { onclick: () => set(Array.from({ length: 15 }, (_, i) => i + 7)) }, "07:00–21:00"),
      h("button", { onclick: () => set([]) }, "None"),
    ),
  );
};

function onConnectCard(wanted: OnConnect, current: Settings) {
  const save = (change: Partial<OnConnect>) => act(api.setOnConnect({ ...(app.state?.on_connect ?? wanted), ...change }));
  const row = (label: string, on: boolean, flip: (on: boolean) => void, control: HTMLElement | null, note?: string) =>
    h(
      "div",
      { class: "connect-row" },
      toggle(on, flip, label),
      h("div", { class: "connect-label" }, label, note ? h("div", { class: "muted small" }, note) : null),
      control ? h("div", { class: "connect-control" }, control) : null,
    );
  // Switching a setting on starts from the value the clock has now.
  const setting = <K extends keyof Settings>(key: K, label: string, control: Control<Settings[K]>) => {
    const value = wanted[key] as Settings[K] | null;
    const put = (v: Settings[K] | null) => save({ [key]: v } as Partial<OnConnect>);
    return row(label, value !== null, (on) => put(on ? current[key] : null), value !== null ? control(value, put) : null);
  };
  return card(
    "When the clock connects",
    h(
      "p",
      { class: "muted small" },
      "Set these on the clock every time it connects, including automatic reconnects. Anything switched off stays as it is on the clock. Changes here apply from the next connect.",
    ),
    row(
      "Set the time from this PC",
      wanted.set_time,
      (on) => save({ set_time: on }),
      null,
      "The phone app always does this. If alarms, plans or settings stop loading from the clock, turn it back on.",
    ),
    setting("screen_brightness", "Brightness", slider),
    setting("screen_color", "Main screen colour", colorPicker),
    setting("sub_screen_color", "Sub screen colour", colorPicker),
    setting("hour_clock", "Clock format", clockFormat),
    setting("temp_unit", "Temperature", tempUnit),
    setting("voice_value", "Voice volume", slider),
    setting("voice_tip", "Voice", voiceType),
    setting("infrared_control", "Infrared remote", (v, set) => segmented(v ? 1 : 0, [[1, "On"], [0, "Off"]], (n) => set(n === 1))),
    setting("chime", "Hourly chime", hourPicker),
  );
}

function imageCard() {
  const preview = h("img", { class: "standby-preview hidden", alt: "Standby image preview" }) as HTMLImageElement;
  const send = h("button", { class: "primary", disabled: true }, "Send to clock") as HTMLButtonElement;
  const file = h("input", {
    type: "file",
    accept: "image/*",
    onchange: async () => {
      const f = file.files?.[0];
      if (!f) return;
      const png = await act(api.prepareImage(await readFile(f)));
      if (!png) return;
      if (preview.src) URL.revokeObjectURL(preview.src);
      preview.src = URL.createObjectURL(new Blob([png], { type: "image/png" }));
      preview.classList.remove("hidden");
      send.disabled = false;
    },
  }) as HTMLInputElement;
  send.addEventListener("click", async () => {
    if (!app.connected) return toast("Connect to the clock first.", "error");
    if (!confirm("Sending the picture takes about five minutes. Keep the clock close and don't send other commands meanwhile. Continue?")) return;
    send.disabled = true;
    await act(api.sendImage(), "Picture sent");
    send.disabled = false;
  });
  return h(
    "details",
    { class: "card advanced" },
    h("summary", {}, "Advanced: standby picture (experimental)"),
    h(
      "p",
      { class: "muted small" },
      "The phone app has code for a 320×480 standby picture but no button for it, so it is untested. The picture is cropped to fill the screen and sent as raw RGB565 (300 KB).",
    ),
    h("div", { class: "row" }, file, send),
    preview,
  );
}

export function settingsTab(): Tab {
  const body = h("div", {});
  const image = imageCard();

  const update = (f: (s: Settings) => void) => {
    if (!app.state) return;
    const next = structuredClone(app.state.settings);
    f(next);
    act(api.updateSettings(next));
  };

  const el = h("div", {}, h("h1", {}, "Settings"), body, image);
  return {
    id: "settings",
    title: "Settings",
    el,
    render() {
      const s = app.state?.settings;
      if (!s) return;
      clear(
        body,
        !app.connected ? h("p", { class: "notice" }, "Connect to the clock to change its settings. They are read from the clock each time it connects. You can still choose what happens on connect, further down.") : null,
        h(
          "div",
          { class: "grid2" },
          card(
            "Display",
            field("Brightness", slider(s.screen_brightness, (v) => update((n) => (n.screen_brightness = v)))),
            field("Main screen colour", colorPicker(s.screen_color, (c) => update((n) => (n.screen_color = c)))),
            field("Sub screen colour", colorPicker(s.sub_screen_color, (c) => update((n) => (n.sub_screen_color = c)))),
            field("Clock format", clockFormat(s.hour_clock, (v) => update((n) => (n.hour_clock = v)))),
            field("Temperature", tempUnit(s.temp_unit, (v) => update((n) => (n.temp_unit = v)))),
          ),
          card(
            "Sound and control",
            field("Voice volume", slider(s.voice_value, (v) => update((n) => (n.voice_value = v)))),
            field("Voice", voiceType(s.voice_tip, (v) => update((n) => (n.voice_tip = v)))),
            field("Infrared remote", toggle(s.infrared_control, (on) => update((n) => (n.infrared_control = on)))),
          ),
        ),
        card(
          "Hourly chime",
          h("p", { class: "muted small" }, "The clock chimes at the start of each selected hour. Select none to turn the chime off."),
          hourPicker(s.chime, (v) => update((n) => (n.chime = v))),
        ),
        h(
          "div",
          { class: "row" },
          h("button", { disabled: !app.connected, onclick: () => act(api.sendAllSettings(), "All settings sent") }, "Send all settings"),
          h("span", { class: "muted small" }, "Settings are read back from the clock each time it connects."),
        ),
        h("div", { class: "spacer" }),
        onConnectCard(app.state!.on_connect, s),
      );
    },
  };
}
