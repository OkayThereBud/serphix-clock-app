// Advanced: send hand-made commands to probe codes the phone app never uses.
import { api } from "../api";
import { act, app, h, toast } from "../ui";

// Codes in the app's command table that no screen sends; meanings are guesses.
const CODES: [number, string][] = [
  [0x21, "Bluetooth speaker?"],
  [0x25, "Standby page text?"],
  [0x2a, "Daylight saving (DST)?"],
  [0x2c, "Voice control?"],
  [0x2e, "Chime on/off?"],
  [0x35, "Unknown (between voice upload and play)"],
  [0x39, "Unknown (next to workout control)"],
  [0x27, "Voice type (known: 1–3)"],
  [0x29, "Chime hours (known)"],
  [0x22, "Brightness (known)"],
];

// Ready-made probes: [code, JSON, what to look for].
const PROBES: [number, string, string][] = [
  [0x2a, '{"dst":1}', "Clock jumps an hour? 0x40 shows dst:1?"],
  [0x2a, '{"dst":0}', "Undo DST"],
  [0x25, '{"standby_page_text":"HELLO"}', "Text on the standby screen?"],
  [0x2e, '{"chime_switch":0}', "Hourly chime stops?"],
  [0x2e, '{"chime_switch":1}', "Hourly chime back on"],
  [0x2c, '{"voice_control":1}', "Clock reacts to spoken commands?"],
  [0x21, '{"bluetoohspeaker":0}', "Bluetooth speaker off? (on by default) The clock should vanish as an audio device"],
  [0x21, '{"bluetoohspeaker":1}', "Bluetooth speaker back on"],
  [0x27, '{"voice_tip":4}', "A fourth built-in voice? Listen at the next chime or countdown"],
  [0x35, '{"play":1}', "Shaped like play-voice (0x36)"],
];

const hex2 = (n: number) => n.toString(16).toUpperCase().padStart(2, "0");

export function rawPanel() {
  let warned = false;
  const code = h("input", { class: "mono raw-code", value: "2A", maxlength: 2, title: "Command code in hex" }) as HTMLInputElement;
  const pick = h(
    "select",
    {
      onchange: () => {
        if (pick.value) code.value = pick.value;
        pick.value = "";
      },
    },
    h("option", { value: "" }, "Pick a code…"),
    ...CODES.map(([c, l]) => h("option", { value: hex2(c) }, `0x${hex2(c)}  ${l}`)),
  ) as HTMLSelectElement;
  const json = h("textarea", { class: "mono raw-input", rows: 3, spellcheck: false }, '{"dst":1}') as HTMLTextAreaElement;
  const hex = h("textarea", { class: "mono raw-input", rows: 3, spellcheck: false, placeholder: "7F 2A 00 07 7B 22 64 73 74 22 3A 31 7D" }) as HTMLTextAreaElement;
  const history = h("div", { class: "raw-history" });

  let mode: "json" | "hex" = "json";
  const jsonPane = h("div", {}, h("div", { class: "row" }, h("span", { class: "muted small" }, "Code 0x"), code, pick), h("div", { class: "row" }, json));
  const hexPane = h(
    "div",
    { class: "hidden" },
    h("p", { class: "muted small" }, "Sent exactly as typed, split into 20-byte writes. Start with 7F and the code yourself."),
    hex,
  );
  const tabs = h("div", { class: "segmented" });
  const setMode = (m: typeof mode) => {
    mode = m;
    jsonPane.classList.toggle("hidden", m !== "json");
    hexPane.classList.toggle("hidden", m !== "hex");
    [...tabs.children].forEach((b, i) => b.classList.toggle("on", (i === 0) === (m === "json")));
  };
  tabs.append(h("button", { onclick: () => setMode("json") }, "JSON frame"), h("button", { onclick: () => setMode("hex") }, "Raw hex"));
  setMode("json");

  const send = async () => {
    if (!app.connected) return toast("Connect to the clock first.", "error");
    if (!warned) {
      if (!confirm("These commands are not used by the phone app, so nobody knows exactly what they do. Most likely the clock ignores what it doesn't understand, but an unknown code could change or reset a setting. Watch the trace below and the clock. Continue?"))
        return;
      warned = true;
    }
    let what: string;
    let p: Promise<void>;
    if (mode === "json") {
      const c = parseInt(code.value.trim().replace(/^0x/i, ""), 16);
      if (!(c >= 0 && c <= 0x7f)) return toast("The code is one hex byte, 00–7F.", "error");
      try {
        JSON.parse(json.value);
      } catch (e) {
        return toast(`Not valid JSON: ${(e as Error).message}`, "error");
      }
      what = `0x${hex2(c)} ${json.value.trim()}`;
      p = api.rawJson(c, json.value);
    } else {
      what = `hex ${hex.value.trim()}`;
      p = api.rawHex(hex.value);
    }
    const ok = (await act(p.then(() => true))) === true;
    history.prepend(h("div", { class: `raw-sent ${ok ? "" : "error"}` }, h("span", { class: "muted" }, new Date().toLocaleTimeString()), " ", what));
  };

  const reread = async () => {
    const dev = app.state?.last_device;
    if (!dev) return toast("No clock to reconnect to.", "error");
    await act(api.disconnect());
    await act(api.connect(dev.id, dev.name), "Reconnected; settings read back (see the info lines in the trace)");
  };

  return h(
    "details",
    { class: "card advanced" },
    h("summary", {}, "Advanced: raw command (experimental)"),
    h(
      "p",
      { class: "muted small" },
      "Probe command codes the phone app has in its table but never sends. The clock only reports its settings (0x40) when it connects, so use ",
      h("b", {}, "Reconnect"),
      " afterwards and compare the settings line in the trace.",
    ),
    h("div", { class: "row" }, tabs),
    jsonPane,
    hexPane,
    h(
      "div",
      { class: "row" },
      h("button", { class: "primary", onclick: send }, "Send"),
      h("button", { onclick: reread, title: "Disconnect and connect again so the clock sends its settings" }, "Reconnect"),
    ),
    h("h3", {}, "Suggested probes"),
    h(
      "div",
      { class: "probes" },
      ...PROBES.map(([c, j, note]) =>
        h(
          "button",
          {
            class: "probe",
            title: note,
            onclick: () => {
              setMode("json");
              code.value = hex2(c);
              json.value = j;
            },
          },
          h("code", {}, `0x${hex2(c)} ${j}`),
          h("span", { class: "muted small" }, note),
        ),
      ),
    ),
    history,
  );
}
