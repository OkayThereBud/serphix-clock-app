import { api, fmtMmss, type Amrap, type CustomPlan, type Emom, type Plan, type Tabata } from "../api";
import { act, app, card, clear, field, h, mmssInput, numberInput, toast } from "../ui";
import type { Tab } from "../main";

type Kind = "tabata" | "emom" | "amrap" | "custom" | "saved";

/** Mirrors `Plan::from_slot_body` in the Rust crate. */
export function planFromSlot(body: Record<string, unknown> | null): Plan | null {
  if (!body) return null;
  const n = (k: string) => Number(body[k] ?? 0);
  if ("tabata_switch" in body) {
    return {
      kind: "tabata",
      exercise_time: n("exercise_time"),
      reset_time: n("reset_time"),
      action_num: n("action_num"),
      exercise_round: n("exercise_round"),
      round_interval: n("round_interval"),
      exercise_name: (body.exercise_name as string[]) ?? [],
    };
  }
  if ("emom_switch" in body) return { kind: "emom", exercise_time: n("exercise_time"), exercise_round: n("exercise_round") };
  if ("amrap_switch" in body) return { kind: "amrap", exercise_time: n("exercise_time"), exercise_round: n("exercise_round"), round_interval: n("round_interval") };
  if (Array.isArray(body.exercise_item)) {
    return {
      kind: "custom",
      preparation_time: n("preparation_time"),
      exercise_name: String(body.exercise_name ?? "Custom Mode"),
      exercise_round: n("exercise_round"),
      round_interval: n("round_interval"),
      exercise_item: body.exercise_item as CustomPlan["exercise_item"],
    };
  }
  return null;
}

export function describePlan(p: Plan): [string, string] {
  switch (p.kind) {
    case "tabata":
      return ["Tabata", `${fmtMmss(p.exercise_time)} work · ${fmtMmss(p.reset_time)} rest · ${p.action_num} actions · ${p.exercise_round} rounds`];
    case "emom":
      return ["EMOM", `${fmtMmss(p.exercise_time)} · ${p.exercise_round} rounds`];
    case "amrap":
      return ["AMRAP", `${fmtMmss(p.exercise_time)} · ${p.exercise_round} rounds · ${fmtMmss(p.round_interval)} rest`];
    case "custom":
      return [p.exercise_name || "Custom Mode", `${p.exercise_item.length} items · ${p.exercise_round} rounds`];
  }
}

const newCustom = (): CustomPlan => ({
  preparation_time: 10,
  exercise_name: "Custom Mode",
  exercise_round: 1,
  round_interval: 30,
  exercise_item: [
    { item_name: "Exercise", item_time: 40, item_type: 1 },
    { item_name: "Rest", item_time: 20, item_type: 2 },
  ],
});

export function workoutsTab(): Tab {
  let view: Kind = (localStorage.getItem("workout-view") as Kind) ?? "tabata";
  let tabata: Tabata | null = null;
  let emom: Emom | null = null;
  let amrap: Amrap | null = null;
  let custom: CustomPlan = JSON.parse(localStorage.getItem("custom-draft") ?? "null") ?? newCustom();
  let dirty = false;
  // Slot being edited per form, so Save overwrites it.
  const editing: Partial<Record<Kind, number>> = {};

  const sub = h("div", { class: "subtabs" });
  const body = h("div", {});

  const touch = () => {
    dirty = true;
    localStorage.setItem("custom-draft", JSON.stringify(custom));
  };

  const asPlan = (k: Kind): Plan | null => {
    if (k === "tabata" && tabata) return { kind: "tabata", ...tabata };
    if (k === "emom" && emom) return { kind: "emom", ...emom };
    if (k === "amrap" && amrap) return { kind: "amrap", ...amrap };
    if (k === "custom") return { kind: "custom", ...custom };
    return null;
  };

  const actions = (k: Kind) => {
    const slot = editing[k];
    return h(
      "div",
      { class: "row" },
      h(
        "button",
        {
          class: "primary big-btn",
          onclick: () => {
            const p = asPlan(k);
            if (p) act(api.startWorkout(p), "Workout started on the clock");
          },
        },
        "Start on clock",
      ),
      h(
        "button",
        {
          onclick: async () => {
            const p = asPlan(k);
            if (!p) return;
            const used = await act(api.savePlan(slot ?? null, p));
            if (used !== undefined) {
              editing[k] = used;
              toast(`Saved to slot ${used}`, "ok");
              draw();
            }
          },
        },
        slot ? `Save to slot ${slot}` : "Save to a plan slot",
      ),
      slot
        ? h(
            "button",
            {
              onclick: () => {
                delete editing[k];
                draw();
              },
            },
            "Save as new instead",
          )
        : null,
    );
  };

  const tabataForm = () => {
    const t = tabata!;
    const names = h("div", { class: "names" });
    const drawNames = () => {
      while (t.exercise_name.length < t.action_num) t.exercise_name.push(`Action${t.exercise_name.length + 1}`);
      t.exercise_name.length = t.action_num;
      clear(
        names,
        ...t.exercise_name.map((n, i) =>
          h("input", { type: "text", value: n, maxlength: 20, onchange: (e: Event) => ((t.exercise_name[i] = (e.target as HTMLInputElement).value), touch()) }),
        ),
      );
    };
    drawNames();
    return card(
      "Tabata",
      h(
        "div",
        { class: "form-grid" },
        field("Work time", mmssInput(t.exercise_time, (v) => ((t.exercise_time = v), touch()))),
        field("Rest time", mmssInput(t.reset_time, (v) => ((t.reset_time = v), touch()))),
        field("Actions (1–8)", numberInput(t.action_num, 1, 8, (v) => ((t.action_num = v), touch(), drawNames()))),
        field("Rounds (1–59)", numberInput(t.exercise_round, 1, 59, (v) => ((t.exercise_round = v), touch()))),
        field("Rest between rounds", mmssInput(t.round_interval, (v) => ((t.round_interval = v), touch()))),
      ),
      field("Action names", names),
      actions("tabata"),
    );
  };

  const emomForm = () => {
    const e = emom!;
    return card(
      "EMOM: every minute on the minute",
      h(
        "div",
        { class: "form-grid" },
        field("Interval", mmssInput(e.exercise_time, (v) => ((e.exercise_time = v), touch()))),
        field("Rounds (1–59)", numberInput(e.exercise_round, 1, 59, (v) => ((e.exercise_round = v), touch()))),
      ),
      actions("emom"),
    );
  };

  const amrapForm = () => {
    const a = amrap!;
    return card(
      "AMRAP: as many rounds as possible",
      h(
        "div",
        { class: "form-grid" },
        field("Time", mmssInput(a.exercise_time, (v) => ((a.exercise_time = v), touch()))),
        field("Rounds (1–59)", numberInput(a.exercise_round, 1, 59, (v) => ((a.exercise_round = v), touch()))),
        field("Rest between rounds", mmssInput(a.round_interval, (v) => ((a.round_interval = v), touch()))),
      ),
      actions("amrap"),
    );
  };

  const customForm = () => {
    const c = custom;
    const items = h("div", { class: "items" });
    const drawItems = () =>
      clear(
        items,
        ...c.exercise_item.map((it, i) =>
          h(
            "div",
            { class: `item-row ${it.item_type === 2 ? "rest" : ""}` },
            h("span", { class: "item-n" }, String(i + 1)),
            h(
              "select",
              { onchange: (e: Event) => ((it.item_type = Number((e.target as HTMLSelectElement).value)), touch(), drawItems()) },
              h("option", { value: "1", selected: it.item_type === 1 }, "Exercise"),
              h("option", { value: "2", selected: it.item_type === 2 }, "Rest"),
            ),
            h("input", { type: "text", value: it.item_name, maxlength: 20, class: "grow", onchange: (e: Event) => ((it.item_name = (e.target as HTMLInputElement).value), touch()) }),
            mmssInput(it.item_time, (v) => ((it.item_time = v), touch())),
            h("button", { class: "icon", title: "Move up", disabled: i === 0, onclick: () => (c.exercise_item.splice(i - 1, 0, ...c.exercise_item.splice(i, 1)), touch(), drawItems()) }, "↑"),
            h("button", { class: "icon", title: "Move down", disabled: i === c.exercise_item.length - 1, onclick: () => (c.exercise_item.splice(i + 1, 0, ...c.exercise_item.splice(i, 1)), touch(), drawItems()) }, "↓"),
            h("button", { class: "icon danger", title: "Remove", onclick: () => (c.exercise_item.splice(i, 1), touch(), drawItems()) }, "✕"),
          ),
        ),
      );
    drawItems();
    return card(
      "Custom plan",
      h(
        "div",
        { class: "form-grid" },
        field("Name", h("input", { type: "text", value: c.exercise_name, maxlength: 20, onchange: (e: Event) => ((c.exercise_name = (e.target as HTMLInputElement).value), touch()) })),
        field("Rounds (1–59)", numberInput(c.exercise_round, 1, 59, (v) => ((c.exercise_round = v), touch()))),
        field("Rest between rounds", mmssInput(c.round_interval, (v) => ((c.round_interval = v), touch()))),
        field(
          "10 s get-ready countdown",
          h("label", { class: "switch" }, h("input", { type: "checkbox", checked: c.preparation_time > 0, onchange: (e: Event) => ((c.preparation_time = (e.target as HTMLInputElement).checked ? 10 : 0), touch()) }), h("span", {})),
        ),
      ),
      h("h3", {}, "Steps"),
      items,
      h(
        "div",
        { class: "row" },
        h("button", { onclick: () => (c.exercise_item.push({ item_name: `Exercise ${c.exercise_item.length + 1}`, item_time: 40, item_type: 1 }), touch(), drawItems()) }, "+ Exercise"),
        h("button", { onclick: () => (c.exercise_item.push({ item_name: "Rest", item_time: 20, item_type: 2 }), touch(), drawItems()) }, "+ Rest"),
        h("span", { class: "grow" }),
        h("button", { onclick: () => ((custom = newCustom()), delete editing.custom, touch(), draw()) }, "Start over"),
      ),
      actions("custom"),
    );
  };

  const savedList = () => {
    const plans = app.state?.plans ?? [];
    return card(
      "Plans saved on the clock",
      h("p", { class: "muted small" }, "The clock holds 9 plans. The list is refreshed from the clock each time you connect."),
      h(
        "div",
        { class: "slots" },
        ...plans.map((body, i) => {
          const slot = i + 1;
          const p = planFromSlot(body);
          if (!p) return h("div", { class: "slot empty" }, h("span", { class: "slot-n" }, String(slot)), h("span", { class: "muted" }, body ? "Unknown plan" : "Empty"));
          const [title, detail] = describePlan(p);
          return h(
            "div",
            { class: "slot" },
            h("span", { class: "slot-n" }, String(slot)),
            h("div", { class: "grow" }, h("strong", {}, title), h("div", { class: "muted small" }, detail)),
            h("button", { class: "primary", onclick: () => act(api.startSlot(slot), "Workout started on the clock") }, "Start"),
            h(
              "button",
              {
                onclick: () => {
                  const copy = structuredClone(p);
                  const { kind, ...rest } = copy;
                  if (kind === "tabata") tabata = rest as Tabata;
                  if (kind === "emom") emom = rest as Emom;
                  if (kind === "amrap") amrap = rest as Amrap;
                  if (kind === "custom") custom = rest as CustomPlan;
                  editing[kind] = slot;
                  dirty = true;
                  view = kind;
                  draw();
                },
              },
              "Edit",
            ),
            h("button", { class: "icon", title: "Move up", disabled: slot === 1, onclick: () => act(api.movePlan(slot, true)) }, "↑"),
            h("button", { class: "icon", title: "Move down", disabled: slot === 9, onclick: () => act(api.movePlan(slot, false)) }, "↓"),
            h(
              "button",
              {
                class: "icon danger",
                title: "Delete",
                onclick: () => {
                  if (confirm(`Delete plan ${slot} (${title}) from the clock?`)) act(api.deletePlan(slot));
                },
              },
              "✕",
            ),
          );
        }),
      ),
    );
  };

  const control = card(
    "Running workout",
    h(
      "div",
      { class: "row" },
      h("button", { onclick: () => act(api.workoutControl("pause_resume")) }, "Pause / resume"),
      h("button", { class: "danger", onclick: () => act(api.workoutControl("back")) }, "Stop and go back"),
    ),
  );

  const titles: [Kind, string][] = [
    ["tabata", "Tabata"],
    ["emom", "EMOM"],
    ["amrap", "AMRAP"],
    ["custom", "Custom plan"],
    ["saved", "Saved plans"],
  ];

  function draw() {
    localStorage.setItem("workout-view", view);
    clear(
      sub,
      ...titles.map(([k, t]) =>
        h(
          "button",
          {
            class: k === view ? "active" : "",
            onclick: () => {
              view = k;
              draw();
            },
          },
          t,
        ),
      ),
    );
    if (!tabata || !emom || !amrap) return;
    const form = view === "tabata" ? tabataForm() : view === "emom" ? emomForm() : view === "amrap" ? amrapForm() : view === "custom" ? customForm() : savedList();
    clear(body, form, control);
  }

  const el = h("div", {}, h("h1", {}, "Workouts"), sub, body);
  return {
    id: "workouts",
    title: "Workouts",
    el,
    render() {
      const p = app.state?.presets;
      if (p && (!dirty || !tabata)) {
        tabata = structuredClone(p.tabata);
        emom = structuredClone(p.emom);
        amrap = structuredClone(p.amrap);
        draw();
        return;
      }
      // Re-render forms only when nothing is being edited; the saved list always follows the clock.
      if (view === "saved" || !body.firstChild) draw();
    },
  };
}
