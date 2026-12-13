import { api, on, type TraceEntry } from "../api";
import { act, card, clear, h, toast } from "../ui";
import type { Tab } from "../main";
import { rawPanel } from "./raw";

const MAX_ROWS = 2000;

export function debugTab(): Tab {
  const rows: TraceEntry[] = [];
  let paused = false;
  let filter = "";
  const table = h("div", { class: "trace" });
  const fileInfo = h("span", { class: "muted small" });
  const fileToggle = h("input", { type: "checkbox" }) as HTMLInputElement;

  const rowEl = (e: TraceEntry) =>
    h(
      "div",
      { class: `trace-row ${e.dir}` },
      h("span", { class: "t" }, e.time),
      h("span", { class: "d" }, e.dir.toUpperCase()),
      h("span", { class: "l" }, e.label, e.len ? h("span", { class: "muted" }, ` [${e.len}]`) : null),
      e.hex ? h("code", { class: "x" }, e.hex) : null,
    );
  const matches = (e: TraceEntry) => !filter || `${e.label} ${e.hex} ${e.dir}`.toLowerCase().includes(filter);
  const redraw = () => {
    clear(table, ...rows.filter(matches).map(rowEl));
    table.scrollTop = table.scrollHeight;
  };

  on.trace((e) => {
    rows.push(e);
    if (rows.length > MAX_ROWS) rows.splice(0, rows.length - MAX_ROWS);
    if (paused || !matches(e)) return;
    const stick = table.scrollTop + table.clientHeight >= table.scrollHeight - 8;
    table.append(rowEl(e));
    while (table.childElementCount > MAX_ROWS) table.firstChild?.remove();
    if (stick) table.scrollTop = table.scrollHeight;
  });

  const showFile = (p: string | null) => {
    fileToggle.checked = !!p;
    fileInfo.textContent = p ? `Writing to ${p}` : "";
  };
  api.traceFile().then(showFile);
  fileToggle.addEventListener("change", async () => showFile((await act(api.setTraceFile(fileToggle.checked))) ?? null));

  const el = h(
    "div",
    { class: "debug" },
    h("h1", {}, "Debug"),
    rawPanel(),
    card(
      null,
      h(
        "div",
        { class: "row" },
        h("input", {
          type: "search",
          placeholder: "Filter…",
          oninput: (e: Event) => {
            filter = (e.target as HTMLInputElement).value.toLowerCase();
            redraw();
          },
        }),
        h(
          "button",
          {
            onclick: (e: Event) => {
              paused = !paused;
              (e.target as HTMLButtonElement).textContent = paused ? "Resume" : "Pause";
              if (!paused) redraw();
            },
          },
          "Pause",
        ),
        h("button", { onclick: () => ((rows.length = 0), redraw()) }, "Clear"),
        h(
          "button",
          {
            onclick: async () => {
              const text = rows.map((r) => `${r.time} ${r.dir} ${r.label} [${r.len}] ${r.hex}`).join("\n");
              await navigator.clipboard.writeText(text);
              toast("Trace copied", "ok");
            },
          },
          "Copy",
        ),
        h("span", { class: "grow" }),
        h("label", { class: "check small" }, fileToggle, "Save to a log file"),
      ),
      fileInfo,
      table,
      h("p", { class: "muted small" }, "TX = sent to the clock (whole frame, before it is split into 20-byte writes). RX = raw notifications. Start the app with --trace to log from launch."),
    ),
  );

  return { id: "debug", title: "Debug", el, render() {} };
}
