// Small DOM helpers shared by every tab.
import type { State, Status } from "./api";

type Child = Node | string | number | null | undefined | false;
type Attrs = Record<string, unknown>;

/** Creates an element. `on*` attributes become listeners; `class`, `style`, `value`, `checked` are set directly. */
export function h<K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Attrs = {}, ...children: Child[]): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === undefined || v === null || v === false) continue;
    if (k.startsWith("on") && typeof v === "function") {
      el.addEventListener(k.slice(2).toLowerCase(), v as EventListener);
    } else if (k === "class") {
      el.className = String(v);
    } else if (k === "style") {
      el.setAttribute("style", String(v));
    } else if (k === "value" || k === "checked" || k === "disabled" || k === "selected") {
      (el as unknown as Record<string, unknown>)[k] = v;
    } else {
      el.setAttribute(k, v === true ? "" : String(v));
    }
  }
  for (const c of children) {
    if (c === null || c === undefined || c === false) continue;
    el.append(c instanceof Node ? c : String(c));
  }
  return el;
}

export function clear(el: HTMLElement, ...children: Child[]) {
  el.replaceChildren();
  for (const c of children) if (c !== null && c !== undefined && c !== false) el.append(c instanceof Node ? c : String(c));
}

let toastBox: HTMLElement | null = null;
export function toast(text: string, kind: "info" | "error" | "ok" = "info") {
  if (!toastBox) {
    toastBox = h("div", { class: "toasts" });
    document.body.append(toastBox);
  }
  const t = h("div", { class: `toast ${kind}` }, text);
  toastBox.append(t);
  setTimeout(() => t.classList.add("gone"), kind === "error" ? 6000 : 3000);
  setTimeout(() => t.remove(), kind === "error" ? 6500 : 3500);
}

/** Runs a command, shows errors as a toast, and returns whether it worked. */
export async function act<T>(p: Promise<T>, ok?: string): Promise<T | undefined> {
  try {
    const r = await p;
    if (ok) toast(ok, "ok");
    return r;
  } catch (e) {
    toast(String(e), "error");
    return undefined;
  }
}

/** Two number boxes for minutes and seconds, as an MMSS integer. */
export function mmssInput(value: number, onChange: (v: number) => void, maxMin = 59) {
  const m = Math.floor(value / 100);
  const s = value % 100;
  const mi = h("input", { type: "number", min: 0, max: maxMin, value: String(m), class: "num2" });
  const si = h("input", { type: "number", min: 0, max: 59, value: String(s), class: "num2" });
  const fire = () => {
    const mm = clamp(parseInt(mi.value) || 0, 0, maxMin);
    const ss = clamp(parseInt(si.value) || 0, 0, 59);
    onChange(mm * 100 + ss);
  };
  mi.addEventListener("change", fire);
  si.addEventListener("change", fire);
  return h("span", { class: "mmss" }, mi, h("span", { class: "colon" }, ":"), si);
}

export function numberInput(value: number, min: number, max: number, onChange: (v: number) => void) {
  const i = h("input", { type: "number", min, max, value: String(value), class: "num3" });
  i.addEventListener("change", () => {
    const v = clamp(parseInt(i.value) || min, min, max);
    i.value = String(v);
    onChange(v);
  });
  return i;
}

export const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
export const pad2 = (n: number) => String(n).padStart(2, "0");

export function field(label: string, ...control: Child[]) {
  return h("label", { class: "field" }, h("span", { class: "field-label" }, label), ...control);
}

export function card(title: string | null, ...children: Child[]) {
  return h("section", { class: "card" }, title ? h("h2", {}, title) : null, ...children);
}

/** Global store the tabs read from. */
export const app = {
  state: null as State | null,
  status: { state: "idle", device: null, message: null } as Status,
  get connected() {
    return this.status.state === "connected";
  },
};

export function readFile(file: File): Promise<Uint8Array> {
  return file.arrayBuffer().then((b) => new Uint8Array(b));
}
