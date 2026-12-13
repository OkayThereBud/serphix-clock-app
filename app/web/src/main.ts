import "./style.css";
import { api, on, type Found, type Status } from "./api";
import { act, app, clear, h, toast } from "./ui";
import { clockTab } from "./tabs/clock";
import { timerTab } from "./tabs/timer";
import { alarmsTab } from "./tabs/alarms";
import { workoutsTab } from "./tabs/workouts";
import { settingsTab } from "./tabs/settings";
import { debugTab } from "./tabs/debug";

export interface Tab {
  id: string;
  title: string;
  el: HTMLElement;
  /** Called when the saved state or the connection changes. */
  render(): void;
}

const tabs: Tab[] = [clockTab(), timerTab(), alarmsTab(), workoutsTab(), settingsTab(), debugTab()];

const statusText: Record<Status["state"], string> = {
  idle: "Not connected",
  scanning: "Scanning…",
  connecting: "Connecting…",
  connected: "Connected",
  reconnecting: "Reconnecting…",
};

const nav = h("nav", { class: "tabs" });
const main = h("main", { class: "content" });
const conn = h("div", { class: "conn" });
const progress = h("div", { class: "progress hidden" });

function show(id: string) {
  for (const t of tabs) {
    t.el.classList.toggle("hidden", t.id !== id);
    nav.querySelector(`[data-tab="${t.id}"]`)?.classList.toggle("active", t.id === id);
  }
  localStorage.setItem("tab", id);
}

for (const t of tabs) {
  nav.append(h("button", { "data-tab": t.id, onclick: () => show(t.id) }, t.title));
  t.el.classList.add("tab");
  main.append(t.el);
}

function renderConn() {
  const s = app.status;
  const dev = s.device ?? app.state?.last_device ?? null;
  const busy = s.state === "scanning" || s.state === "connecting";
  clear(
    conn,
    h("div", { class: `dot ${s.state}` }),
    h(
      "div",
      { class: "conn-text" },
      h("strong", {}, statusText[s.state]),
      dev ? h("span", { class: "muted" }, dev.name || dev.id) : null,
      s.message ? h("span", { class: "conn-msg" }, s.message) : null,
    ),
    h(
      "div",
      { class: "conn-buttons" },
      s.state === "connected" || s.state === "reconnecting"
        ? h("button", { onclick: () => act(api.disconnect()) }, s.state === "reconnecting" ? "Stop" : "Disconnect")
        : h("button", { class: "primary", disabled: busy, onclick: openScan }, "Find clock"),
      s.state === "idle" && app.state?.last_device
        ? h("button", { disabled: busy, onclick: () => act(api.connect(app.state!.last_device!.id, app.state!.last_device!.name)) }, "Reconnect")
        : null,
    ),
    h(
      "label",
      { class: "check small" },
      h("input", {
        type: "checkbox",
        checked: app.state?.auto_reconnect ?? true,
        onchange: (e: Event) => act(api.setAutoReconnect((e.target as HTMLInputElement).checked)),
      }),
      "Reconnect automatically",
    ),
  );
}

async function openScan() {
  const list = h("div", { class: "scan-list" }, h("p", { class: "muted" }, "Scanning for 5 seconds…"));
  const all = h("input", { type: "checkbox" });
  const dlg = h(
    "dialog",
    { class: "modal" },
    h("h2", {}, "Find your clock"),
    h("p", { class: "muted" }, "Turn the clock on and keep it close. Clocks show up as SERPHIX…"),
    list,
    h(
      "div",
      { class: "row" },
      h("label", { class: "check small" }, all, "Show all Bluetooth devices"),
      h("span", { class: "grow" }),
      h("button", { onclick: () => run() }, "Scan again"),
      h("button", { onclick: () => dlg.close() }, "Close"),
    ),
  );
  dlg.addEventListener("close", () => dlg.remove());
  document.body.append(dlg);
  dlg.showModal();

  async function run() {
    clear(list, h("p", { class: "muted" }, "Scanning for 5 seconds…"));
    let found: Found[];
    try {
      found = await api.scan(all.checked);
    } catch (e) {
      clear(list, h("p", { class: "error" }, String(e)));
      return;
    }
    if (!found.length) {
      clear(list, h("p", { class: "muted" }, "No clock found. Is it on and not connected to the phone app?"));
      return;
    }
    clear(
      list,
      ...found.map((d) =>
        h(
          "button",
          {
            class: `scan-item ${d.is_clock ? "clock" : ""}`,
            onclick: async () => {
              dlg.close();
              await act(api.connect(d.id, d.name));
            },
          },
          h("strong", {}, d.name || "(no name)"),
          h("span", { class: "muted" }, `${d.id}${d.rssi != null ? ` · ${d.rssi} dBm` : ""}`),
        ),
      ),
    );
  }
  run();
}

let closeDialog: HTMLDialogElement | null = null;
/** Shown when the window's X is pressed. Escape and Cancel keep the window open. */
function askClose() {
  if (closeDialog) return;
  const dlg = h(
    "dialog",
    { class: "modal" },
    h("h2", {}, "Close SERPHIX Clock?"),
    h("p", { class: "muted" }, "In the tray, the app keeps running and stays connected to the clock. Closing it disconnects the clock."),
    h(
      "div",
      { class: "row" },
      h("button", { onclick: () => dlg.close() }, "Cancel"),
      h("span", { class: "grow" }),
      h("button", { class: "danger", onclick: () => pick(api.quit()) }, "Close the app"),
      h("button", { class: "primary", autofocus: true, onclick: () => pick(api.hideToTray()) }, "Minimize to tray"),
    ),
  );
  const pick = (p: Promise<void>) => {
    dlg.close();
    act(p);
  };
  dlg.addEventListener("close", () => {
    dlg.remove();
    closeDialog = null;
  });
  closeDialog = dlg;
  document.body.append(dlg);
  dlg.showModal();
}

let progressLabel = "";
function renderProgress(p: { label: string; sent: number; total: number; done: boolean }) {
  if (p.done) {
    progress.classList.add("hidden");
    return;
  }
  progress.classList.remove("hidden");
  const pct = p.total ? Math.floor((p.sent * 100) / p.total) : 0;
  if (progressLabel !== p.label || !progress.firstChild) {
    progressLabel = p.label;
    clear(
      progress,
      h("span", { class: "progress-label" }),
      h("div", { class: "bar" }, h("div", { class: "fill" })),
      h("button", { onclick: () => act(api.cancelTransfer()) }, "Cancel"),
    );
  }
  (progress.querySelector(".progress-label") as HTMLElement).textContent = `${p.label}: ${pct}% (${Math.round(p.sent / 1024)} / ${Math.round(p.total / 1024)} KB)`;
  (progress.querySelector(".fill") as HTMLElement).style.width = `${pct}%`;
}

document.querySelector("#app")!.append(
  h("aside", { class: "side" }, h("div", { class: "brand" }, h("span", { class: "logo" }), "SERPHIX Clock"), conn, nav),
  h("div", { class: "main-wrap" }, main, progress),
);

function renderAll() {
  renderConn();
  for (const t of tabs) t.render();
}

async function start() {
  await on.closeRequested(askClose);
  await on.state((s) => {
    app.state = s;
    renderAll();
  });
  await on.status((s) => {
    const was = app.status.state;
    app.status = s;
    if (was !== "connected" && s.state === "connected") toast(`Connected to ${s.device?.name || "the clock"}`, "ok");
    renderAll();
  });
  await on.progress(renderProgress);
  app.state = await api.getState();
  app.status = await api.getStatus();
  show(localStorage.getItem("tab") ?? "clock");
  renderAll();
}
start();
