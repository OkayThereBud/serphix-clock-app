import { api, type Alarm } from "../api";
import { act, app, card, clear, field, h, pad2, readFile, toast } from "../ui";
import type { Tab } from "../main";

const TONES: [string, string][] = [
  ["Bright", "Beep"],
  ["Beep", "Vibration"],
  ["Brisk", "Nature"],
  ["Deep", "Recording"],
];
const toneLabel = (wire: string) => TONES.find(([w]) => w === wire)?.[1] ?? wire;

// Wire day numbers in the app's order: Sun(7), Mon(1) … Sat(6).
const DAYS: [number, string][] = [
  [7, "Sun"],
  [1, "Mon"],
  [2, "Tue"],
  [3, "Wed"],
  [4, "Thu"],
  [5, "Fri"],
  [6, "Sat"],
];

export function alarmSummary(a: Alarm): string {
  let when: string;
  if (a.reminders.some((v) => v !== 0)) {
    const [cc, yy, m, d] = a.reminders;
    when = `once on ${cc * 100 + yy}-${pad2(m)}-${pad2(d)}`;
  } else if (a.repeat.includes(8) || a.repeat.length === 7) {
    when = "every day";
  } else if (!a.repeat.length) {
    when = "once";
  } else {
    when = DAYS.filter(([n]) => a.repeat.includes(n)).map(([, l]) => l).join(", ");
  }
  return `${when} · ${toneLabel(a.prompt_tone)}`;
}

function editAlarm(initial: Alarm | null, save: (a: Alarm) => void) {
  const a: Alarm = initial
    ? structuredClone(initial)
    : { switch_alarm_clock: 1, time: 700, reminders: [0, 0, 0, 0], repeat: [8], prompt_tone: "Bright" };
  let mode: "weekly" | "date" = a.reminders.some((v) => v) ? "date" : "weekly";

  const time = h("input", { type: "time", value: `${pad2(Math.floor(a.time / 100))}:${pad2(a.time % 100)}` });
  const today = new Date();
  const dateVal = a.reminders.some((v) => v)
    ? `${a.reminders[0] * 100 + a.reminders[1]}-${pad2(a.reminders[2])}-${pad2(a.reminders[3])}`
    : `${today.getFullYear()}-${pad2(today.getMonth() + 1)}-${pad2(today.getDate())}`;
  const date = h("input", { type: "date", value: dateVal });
  const days = new Set(a.repeat.includes(8) ? DAYS.map(([n]) => n) : a.repeat);
  const dayBox = h("div", { class: "chips" });
  const drawDays = () =>
    clear(
      dayBox,
      ...DAYS.map(([n, l]) =>
        h(
          "button",
          {
            class: `chip ${days.has(n) ? "on" : ""}`,
            onclick: () => {
              days.has(n) ? days.delete(n) : days.add(n);
              drawDays();
            },
          },
          l,
        ),
      ),
      h(
        "button",
        {
          class: `chip ${days.size === 7 ? "on" : ""}`,
          onclick: () => {
            if (days.size === 7) days.clear();
            else DAYS.forEach(([n]) => days.add(n));
            drawDays();
          },
        },
        "Every day",
      ),
    );
  drawDays();
  const tone = h("select", {}, ...TONES.map(([w, l]) => h("option", { value: w, selected: w === a.prompt_tone }, l)));
  const weeklyRow = field("Repeat on", dayBox);
  const dateRow = field("Date", date);
  const modeSel = h(
    "select",
    {
      onchange: () => {
        mode = modeSel.value as typeof mode;
        weeklyRow.classList.toggle("hidden", mode !== "weekly");
        dateRow.classList.toggle("hidden", mode !== "date");
      },
    },
    h("option", { value: "weekly", selected: mode === "weekly" }, "Weekly"),
    h("option", { value: "date", selected: mode === "date" }, "One date (calendar)"),
  );
  weeklyRow.classList.toggle("hidden", mode !== "weekly");
  dateRow.classList.toggle("hidden", mode !== "date");

  const dlg = h(
    "dialog",
    { class: "modal" },
    h("h2", {}, initial ? "Edit alarm" : "New alarm"),
    field("Time", time),
    field("Kind", modeSel),
    weeklyRow,
    dateRow,
    field("Tone", tone),
    h(
      "div",
      { class: "row" },
      h("span", { class: "grow" }),
      h("button", { onclick: () => dlg.close() }, "Cancel"),
      h(
        "button",
        {
          class: "primary",
          onclick: () => {
            const [hh, mm] = (time.value || "07:00").split(":").map(Number);
            a.time = hh * 100 + mm;
            a.prompt_tone = tone.value;
            if (mode === "date") {
              const [y, mo, d] = date.value.split("-").map(Number);
              if (!y) return toast("Pick a date.", "error");
              a.reminders = [Math.floor(y / 100), y % 100, mo, d];
              a.repeat = [];
            } else {
              if (!days.size) return toast("Pick at least one day, or use a date.", "error");
              a.reminders = [0, 0, 0, 0];
              a.repeat = days.size === 7 ? [8] : DAYS.map(([n]) => n).filter((n) => days.has(n));
            }
            dlg.close();
            save(a);
          },
        },
        "Save",
      ),
    ),
  );
  dlg.addEventListener("close", () => dlg.remove());
  document.body.append(dlg);
  dlg.showModal();
}

function voiceCard() {
  const rows = h("div", { class: "voices" });
  let recording: number | null = null;
  let lengths: (number | null)[] = [null, null, null];
  const audio = new Audio();

  const draw = () =>
    clear(
      rows,
      ...[1, 2, 3].map((slot) => {
        const len = lengths[slot - 1];
        const file = h("input", {
          type: "file",
          accept: "audio/*,.mp3,.wav,.m4a,.flac,.ogg",
          class: "hidden",
          onchange: async () => {
            const f = file.files?.[0];
            if (!f) return;
            const ext = f.name.split(".").pop() ?? "";
            const secs = await act(api.importVoice(slot, await readFile(f), ext));
            if (secs !== undefined) toast(`Loaded ${secs.toFixed(1)} s into recording ${slot}`, "ok");
            await refresh();
          },
        }) as HTMLInputElement;
        const isRec = recording === slot;
        return h(
          "div",
          { class: "voice-row" },
          h("strong", {}, `Recording ${slot}`),
          h("span", { class: "muted grow" }, isRec ? "● recording…" : len != null ? `${len.toFixed(1)} s ready` : "empty"),
          h(
            "button",
            {
              class: isRec ? "danger" : "",
              disabled: recording !== null && !isRec,
              onclick: async () => {
                if (isRec) {
                  const secs = await act(api.recordStop(slot));
                  recording = null;
                  if (secs !== undefined) toast(`Recorded ${secs.toFixed(1)} s`, "ok");
                  await refresh();
                } else if ((await act(api.recordStart())) !== undefined) {
                  recording = slot;
                  draw();
                }
              },
            },
            isRec ? "Stop" : "Record",
          ),
          h("button", { disabled: recording !== null, onclick: () => file.click() }, "Import file"),
          file,
          h(
            "button",
            {
              disabled: len == null,
              onclick: async () => {
                const wav = await act(api.voicePreview(slot));
                if (!wav) return;
                if (audio.src) URL.revokeObjectURL(audio.src);
                audio.src = URL.createObjectURL(new Blob([wav], { type: "audio/wav" }));
                audio.play();
              },
            },
            "Listen",
          ),
          h(
            "button",
            {
              class: "primary",
              disabled: len == null || !app.connected,
              onclick: async () => {
                const bytes = await act(api.uploadVoice(slot));
                if (bytes !== undefined) toast(`Recording ${slot} sent (${Math.round(bytes / 1024)} KB)`, "ok");
              },
            },
            "Send to clock",
          ),
          h("button", { disabled: !app.connected, onclick: () => act(api.playVoice(slot)) }, "Play on clock"),
        );
      }),
    );
  const refresh = async () => {
    lengths = (await act(api.voiceLengths())) ?? lengths;
    draw();
  };
  refresh();
  return {
    el: card(
      "Voice recordings",
      h("p", { class: "muted small" }, "Three custom sounds for the clock. Recordings are converted to 16 kHz mono MP3, as the phone app does. Alarms with the Recording tone use them."),
      rows,
    ),
    draw,
  };
}

export function alarmsTab(): Tab {
  const list = h("div", { class: "alarm-list" });
  const voices = voiceCard();
  const count = h("span", { class: "muted" });

  const save = (next: Alarm[]) => act(api.saveAlarms(next), app.connected ? "Alarms sent to the clock" : undefined);

  const el = h(
    "div",
    {},
    h("h1", {}, "Alarms"),
    card(
      null,
      h(
        "div",
        { class: "row" },
        h("h2", { class: "grow" }, "Alarms ", count),
        h(
          "button",
          {
            class: "primary",
            onclick: () => {
              const cur = app.state?.alarms ?? [];
              if (cur.filter((a) => a.switch_alarm_clock).length >= 10) return toast("The clock holds at most 10 alarms.", "error");
              editAlarm(null, (a) => save([...cur, a]));
            },
          },
          "Add alarm",
        ),
      ),
      list,
      h("p", { class: "muted small" }, "Alarms that are switched off stay on this PC only, like in the phone app."),
    ),
    voices.el,
  );

  return {
    id: "alarms",
    title: "Alarms & voice",
    el,
    render() {
      voices.draw();
      const cur = app.state?.alarms ?? [];
      count.textContent = `(${cur.filter((a) => a.switch_alarm_clock).length}/10 on)`;
      if (!cur.length) {
        clear(list, h("p", { class: "muted" }, "No alarms yet."));
        return;
      }
      clear(
        list,
        ...cur.map((a, i) =>
          h(
            "div",
            { class: "alarm-row" },
            h("span", { class: "led small" }, `${pad2(Math.floor(a.time / 100))}:${pad2(a.time % 100)}`),
            h("span", { class: "grow" }, alarmSummary(a)),
            h(
              "label",
              { class: "switch" },
              h("input", {
                type: "checkbox",
                checked: a.switch_alarm_clock !== 0,
                onchange: (e: Event) => {
                  const next = cur.map((x) => ({ ...x }));
                  next[i].switch_alarm_clock = (e.target as HTMLInputElement).checked ? 1 : 0;
                  if (next.filter((x) => x.switch_alarm_clock).length > 10) {
                    (e.target as HTMLInputElement).checked = false;
                    return toast("The clock holds at most 10 alarms.", "error");
                  }
                  save(next);
                },
              }),
              h("span", {}),
            ),
            h("button", { onclick: () => editAlarm(a, (b) => save(cur.map((x, j) => (j === i ? b : x)))) }, "Edit"),
            h("button", { class: "danger", onclick: () => save(cur.filter((_, j) => j !== i)) }, "Delete"),
          ),
        ),
      );
    },
  };
}
