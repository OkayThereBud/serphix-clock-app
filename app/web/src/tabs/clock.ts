import { api } from "../api";
import { act, app, card, clear, h, pad2 } from "../ui";
import type { Tab } from "../main";
import { alarmSummary } from "./alarms";

export function clockTab(): Tab {
  const time = h("div", { class: "led big" });
  const date = h("div", { class: "muted center" });
  const alarms = h("div", { class: "alarm-mini" });

  const tick = () => {
    const now = new Date();
    const twelve = app.state?.settings.hour_clock === 12;
    let hr = now.getHours();
    const suffix = twelve ? (hr >= 12 ? " PM" : " AM") : "";
    if (twelve) hr = hr % 12 || 12;
    time.textContent = `${pad2(hr)}:${pad2(now.getMinutes())}:${pad2(now.getSeconds())}${suffix}`;
    date.textContent = now.toLocaleDateString(undefined, { weekday: "long", year: "numeric", month: "long", day: "numeric" });
  };
  setInterval(tick, 250);
  tick();

  const el = h(
    "div",
    {},
    h("h1", {}, "Clock"),
    card(
      "This PC's time",
      time,
      date,
      h(
        "div",
        { class: "row center" },
        h("button", { class: "primary", onclick: () => act(api.syncTime(), "Time sent to the clock") }, "Set the clock to this time"),
      ),
      h("p", { class: "muted center small" }, "The time is also sent every time the app connects, unless you turn that off on the Settings tab."),
    ),
    card("Alarms", alarms),
  );

  return {
    id: "clock",
    title: "Clock",
    el,
    render() {
      tick();
      const list = app.state?.alarms ?? [];
      if (!list.length) {
        clear(alarms, h("p", { class: "muted" }, "No alarms. Add them on the Alarms tab."));
        return;
      }
      clear(
        alarms,
        ...list.map((a, i) =>
          h(
            "div",
            { class: "alarm-row" },
            h("span", { class: "led small" }, `${pad2(Math.floor(a.time / 100))}:${pad2(a.time % 100)}`),
            h("span", { class: "muted grow" }, alarmSummary(a)),
            h(
              "label",
              { class: "switch" },
              h("input", {
                type: "checkbox",
                checked: a.switch_alarm_clock !== 0,
                onchange: (e: Event) => {
                  const next = list.map((x) => ({ ...x }));
                  next[i].switch_alarm_clock = (e.target as HTMLInputElement).checked ? 1 : 0;
                  act(api.saveAlarms(next));
                },
              }),
              h("span", {}),
            ),
          ),
        ),
      );
    },
  };
}
