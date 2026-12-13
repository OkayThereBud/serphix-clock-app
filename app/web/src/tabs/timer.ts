import { api } from "../api";
import { act, card, clamp, field, h, pad2 } from "../ui";
import type { Tab } from "../main";

/** Stopwatch and countdown. The display here runs locally in step with the clock. */
export function timerTab(): Tab {
  // ---- stopwatch
  let swState: "idle" | "running" | "paused" = "idle";
  let swStart = 0;
  let swAcc = 0;
  const swDisplay = h("div", { class: "led big" }, "00:00.00");
  const swButtons = h("div", { class: "row center" });

  const swElapsed = () => swAcc + (swState === "running" ? performance.now() - swStart : 0);
  const swDraw = () => {
    const ms = swElapsed();
    const m = Math.floor(ms / 60000);
    const s = Math.floor(ms / 1000) % 60;
    const cs = Math.floor(ms / 10) % 100;
    swDisplay.textContent = `${pad2(m)}:${pad2(s)}.${pad2(cs)}`;
  };
  const swRender = () => {
    swButtons.replaceChildren(
      swState === "running"
        ? h("button", { class: "primary", onclick: swPause }, "Pause")
        : h("button", { class: "primary", onclick: swRun }, swState === "paused" ? "Resume" : "Start"),
      h("button", { disabled: swState === "idle", onclick: swExit }, "Stop and exit"),
    );
  };
  async function swRun() {
    if ((await act(api.stopwatch("run"))) === undefined) return;
    swStart = performance.now();
    swState = "running";
    swRender();
  }
  async function swPause() {
    if ((await act(api.stopwatch("pause"))) === undefined) return;
    swAcc = swElapsed();
    swState = "paused";
    swRender();
  }
  async function swExit() {
    await act(api.stopwatch("exit"));
    swState = "idle";
    swAcc = 0;
    swRender();
    swDraw();
  }

  // ---- countdown
  let cdState: "idle" | "running" | "paused" = "idle";
  let cdLeft = 0; // ms
  let cdEnd = 0;
  const hours = h("input", { type: "number", min: 0, max: 23, value: "0", class: "num2" });
  const mins = h("input", { type: "number", min: 0, max: 59, value: "5", class: "num2" });
  const secs = h("input", { type: "number", min: 0, max: 59, value: "0", class: "num2" });
  const cdDisplay = h("div", { class: "led big" }, "00:05:00");
  const cdButtons = h("div", { class: "row center" });
  const picked = () => [clamp(+hours.value || 0, 0, 23), clamp(+mins.value || 0, 0, 59), clamp(+secs.value || 0, 0, 59)];
  const cdRemaining = () => (cdState === "running" ? Math.max(0, cdEnd - performance.now()) : cdLeft);
  const cdDraw = () => {
    const ms = cdState === "idle" ? (picked()[0] * 3600 + picked()[1] * 60 + picked()[2]) * 1000 : cdRemaining();
    const t = Math.ceil(ms / 1000);
    cdDisplay.textContent = `${pad2(Math.floor(t / 3600))}:${pad2(Math.floor(t / 60) % 60)}:${pad2(t % 60)}`;
    if (cdState === "running" && ms <= 0) {
      cdState = "idle";
      cdRender();
    }
  };
  for (const i of [hours, mins, secs]) i.addEventListener("input", cdDraw);
  const cdRender = () => {
    for (const i of [hours, mins, secs]) i.disabled = cdState !== "idle";
    cdButtons.replaceChildren(
      cdState === "running"
        ? h("button", { class: "primary", onclick: cdPause }, "Pause")
        : h("button", { class: "primary", onclick: cdRun }, cdState === "paused" ? "Continue" : "Start"),
      h("button", { disabled: cdState === "idle", onclick: cdCancel }, "Cancel"),
    );
  };
  async function cdRun() {
    const [hh, mm, ss] = picked();
    if (cdState === "idle") {
      if (hh + mm + ss === 0) return;
      cdLeft = (hh * 3600 + mm * 60 + ss) * 1000;
    }
    if ((await act(api.countdown("run", hh, mm, ss))) === undefined) return;
    cdEnd = performance.now() + cdLeft;
    cdState = "running";
    cdRender();
  }
  async function cdPause() {
    const [hh, mm, ss] = picked();
    if ((await act(api.countdown("pause", hh, mm, ss))) === undefined) return;
    cdLeft = cdRemaining();
    cdState = "paused";
    cdRender();
  }
  async function cdCancel() {
    const [hh, mm, ss] = picked();
    await act(api.countdown("exit", hh, mm, ss));
    cdState = "idle";
    cdRender();
    cdDraw();
  }

  const loop = () => {
    if (swState === "running") swDraw();
    if (cdState === "running") cdDraw();
    requestAnimationFrame(loop);
  };
  requestAnimationFrame(loop);
  swRender();
  cdRender();

  const el = h(
    "div",
    {},
    h("h1", {}, "Timers"),
    h(
      "div",
      { class: "grid2" },
      card("Stopwatch", swDisplay, swButtons),
      card(
        "Countdown",
        cdDisplay,
        h("div", { class: "row center" }, field("Hours", hours), field("Minutes", mins), field("Seconds", secs)),
        cdButtons,
      ),
    ),
    h("p", { class: "muted small" }, "The time shown here runs on this PC and may drift slightly from the clock's own display."),
  );
  return { id: "timer", title: "Timers", el, render() {} };
}
