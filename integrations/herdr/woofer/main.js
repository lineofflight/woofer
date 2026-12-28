// Which agent woofer speaks for, as a small card floating in the top right
// corner of Herdr's window, with no frame or fill: woofer's cone, moving with
// the voice, over the agent's space and tab on a chip of the theme's
// background, which masks any terminal text beneath it. A kept window, empty
// and 0 by 0, so it takes no room in any layout, waits on `woofer now --json
// --after <n>`, which answers as soon as what woofer is doing changes, and
// opens the card while an agent speaks, but not while you dictate. An agent is
// found by the label it gives itself, its terminal's address, as one on another
// machine does, else by its process. The card tints on hover, and a click on it
// shows the agent.

import { View, div, PathBuilder } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { WebSocket } from "websocket";
import { agents, terminals, knownAgents, exec, hc, run, theme, settings, props, checking, openOverlay, closeOverlay, window as herdrWindow } from "herdr";

// The window that waits: kept, so it comes back on each start, and with no
// frame, so it shows nothing.
const WINDOW = { mod: "woofer", kind: "window", key: "woofer", keep: true, frame: "none", props: { kept: true } };
// The card's height and the range its width fits the label in, and how far it
// sits from the window's right and top edges, all in the px it's written in.
const HEIGHT = 84;
const MIN_WIDTH = 104;
const MAX_WIDTH = 216;
const INSET = 16;
const TOP_INSET = 54;

// A theme color with the alpha `aa`, where it's written as hex.
const alpha = (hex, aa) => (typeof hex === "string" && /^#[0-9a-f]{6}/i.test(hex) ? `${hex.slice(0, 7)}${aa}` : hex);
// How often the card checks the window's corner while it shows, to follow it as
// the window is resized or zoomed.
const FOLLOW_CORNER = 500;
// How long Herdr lets `woofer now` wait, its most: woofer answers within 5 minutes,
// changed or not.
const WAIT = 600000;
// How soon woofer is asked again when it is missing, isn't running or is too old
// to know `now`.
const RETRY = 5000;
// How soon the card asks for the voice's level again when it lost it, or while
// Herdr's window is out of sight.
const RELISTEN = 1000;

// The cone as the menu bar draws an agent speaking, from Cone.swift, scaled
// from its 20 points to 40. Strokes scale lighter than radii so it reads
// refined rather than heavy.
const CONE = 40;
const SCALE = CONE / 20;
const STROKE = 1.45;
const BEZEL = { radius: 9.05 * SCALE, width: 1.1 * STROKE };
const SILENT = { driver: 2.2 * SCALE, driverOpacity: 0.8, flare: 5.25 * SCALE, flareWidth: 0.9 * STROKE, flareOpacity: 0.75 };
const PEAK = { driver: 4.45 * SCALE, driverOpacity: 1, flare: 6.75 * SCALE, flareWidth: 1 * STROKE, flareOpacity: 1 };
const BLUE = { light: "#0056BE", dark: "#33A1FF" };
// How long the cone takes out to a louder level and back to a quieter one, in
// ms: 3 of the time constants of Cone.swift's Ballistics, 25 and 55.
const ATTACK = 75;
const RELEASE = 165;

// The windows that wait, by the name each gives the card it opens, for the card
// to read who speaks from: the copies of a mod share its module.
const watchers = new Map();
const RUN = Math.random().toString(36).slice(2);
let watched = 0;

// A name as woofer gives it, as claude-code, as a program's: Claude Code, where
// Herdr knows no program by it.
const titled = (name) =>
  String(name ?? "")
    .split(/[-_\s]+/)
    .filter(Boolean)
    .map((word) => word[0].toUpperCase() + word.slice(1))
    .join(" ") || "Agent";

// Card width sized tightly to its centered label pill, clamped to [MIN_WIDTH, MAX_WIDTH].
function cardWidth(label) {
  return Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, Math.ceil(44 + String(label ?? "").length * 6.8)));
}

// Where the card's top left goes for it to sit INSET from the right and
// TOP_INSET from the top of Herdr's window, in window pixels, as `at` takes
// them; null where there is no window to measure.
function corner(cardW) {
  try {
    const zoom = Number(settings().zoom) || 1;
    const size = globalThis.window.viewport_size();
    // The window in the px the card is written in, which zoom scales.
    const width = size.width / zoom;
    const height = size.height / zoom;
    // Kept in the window where it's narrower or lower than the card.
    return {
      x: Math.max(0, Math.round((width - cardW - INSET) * zoom)),
      y: Math.max(0, Math.round(Math.min(TOP_INSET, height - HEIGHT - INSET) * zoom)),
    };
  } catch {
    return null;
  }
}

// A terminal's own process and the one in front of it, where its record has them.
function pids(record) {
  const front = record?.foreground?.pid;
  if (typeof front !== "number") return null;
  return typeof record.pid === "number" ? [record.pid, front] : [front];
}

// The same, asked of herdr-core.
async function lookup(address) {
  try {
    return pids(JSON.parse((await hc(["get", address, "--json"])).stdout)) ?? [];
  } catch {
    return [];
  }
}

// What `woofer now --json` says, once it has changed since change `n` where there
// is one: { n, dictating, speaking, speaker }, the speaker { pid, name, project }
// and its `folder` and `label` where it has them. Null when woofer is missing, isn't running or
// answers anything else.
async function now(n) {
  try {
    const args = n === null ? ["now", "--json"] : ["now", "--json", "--after", String(n)];
    const out = await exec("woofer", args, { timeout: WAIT });
    const v = out.code === 0 ? JSON.parse(out.stdout) : null;
    return typeof v?.n === "number" ? v : null;
  } catch {
    return null;
  }
}

// The port speech answers on, wherever WOOFER_PORT moved it; null when it isn't
// running.
async function speechPort() {
  try {
    const out = await exec("woofer", ["status", "--json"]);
    return JSON.parse(out.stdout).speech?.port ?? null;
  } catch {
    return null;
  }
}

// How far, 0 to 1, a voice at `level` moves the cone: Cone.swift's travel for an
// agent.
const travel = (level) => Math.min(Math.max((45 * level - 32) / 12, 0), 1);

// Whether the theme is a dark one: its text is light.
function dark(t) {
  const hex = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})/i.exec(t.foreground);
  if (!hex) return settings().dark;
  const [r, g, b] = hex.slice(1).map((c) => parseInt(c, 16));
  return 0.299 * r + 0.587 * g + 0.114 * b > 127;
}

// The cone, `props.travel` of the way out, 0 to 1. A view of its own, so a level
// redraws it and not the card; GPUI moves it between levels.
class Cone extends View {
  init(props) {
    this.travel = props?.travel ?? 0;
    this.duration = RELEASE;
  }

  update(props) {
    this.duration = props.travel > this.travel ? ATTACK : RELEASE;
    this.travel = props.travel;
  }

  render() {
    const blue = dark(theme()) ? BLUE.dark : BLUE.light;
    const at = (part) => SILENT[part] + (PEAK[part] - SILENT[part]) * this.travel;
    const motion = { duration: this.duration, easing: "ease-out" };
    // A box about the cone's centre that grows and fades with the level.
    const part = (id, radius, opacity) => {
      const start = CONE / 2 - radius;
      const el = div().id(id).absolute().left(start).top(start).w(radius * 2).h(radius * 2).opacity(opacity);
      return ["left", "top", "width", "height", "opacity"].reduce((el, property) => el.transition(property, motion), el);
    };
    // The flare's 2 arcs, cut 36 degrees wide at 3 and 9 o'clock.
    const flare = PathBuilder.stroke(at("flareWidth"))
      .move_to("2.447%", "34.549%").arc_to("50%", "50%", 0, false, true, "97.553%", "34.549%")
      .move_to("97.553%", "65.451%").arc_to("50%", "50%", 0, false, true, "2.447%", "65.451%")
      .build();
    const edge = BEZEL.radius + BEZEL.width / 2;
    return div()
      .relative()
      .size(CONE)
      .flex_none()
      .child(div().absolute().left(CONE / 2 - edge).top(CONE / 2 - edge).size(edge * 2).rounded_full().border(BEZEL.width).border_color(blue))
      .child(part("flare", at("flare"), at("flareOpacity")).child(globalThis.window.paint_path(flare, blue).size_full()))
      .child(part("driver", at("driver"), at("driverOpacity")).rounded_full().bg(blue));
  }
}

// One mod, three copies: what mod.open opens, which opens the window that waits
// and goes; that window, empty, which follows woofer; and the card it opens.
export default class WooferSpeaking extends View {
  init(_props, cx) {
    // Who speaks: { address, name } of an agent Herdr shows, here or on another
    // machine, or { name, project } as woofer names one it doesn't; null for
    // nobody, and while you dictate.
    this.shown = null;
    this.key = "null";
    // The change woofer last said it was at; null until it says, and once it
    // stops answering.
    this.n = null;
    // Each agent terminal's processes, from herdr-core, and the speakers they
    // were last looked up for.
    this.pids = new Map();
    this.looked = new Set();
    // The agents Herdr knows how to start, for the name of one it doesn't show.
    this.known = [];
    // The card's overlay while it shows, its width, where it was opened, and
    // the check that
    // follows the window's corner.
    this.card = null;
    this.cardW = null;
    this.at = null;
    this.following = null;
    // The cards waiting for something to change, to draw it.
    this.waiting = [];
    // The window that opened this copy, where it's the card.
    this.from = null;
    // The card's cone, and the socket that says how loud the voice is.
    this.cone = null;
    this.socket = null;
    if (checking()) return;
    const p = props() ?? {};
    if (p.card) {
      this.from = watchers.get(p.card) ?? null;
      // Its window gone, as when the mod was reloaded: nothing to show.
      if (!this.from) {
        cx.timer.after(0, () => closeOverlay(p.overlay));
        return;
      }
      cx.spawn(async (cx) => {
        for (;;) {
          await this.from.next();
          cx.notify();
        }
      });
      this.cone = cx.new(Cone);
      cx.spawn(async (cx) => {
        for (;;) {
          await this.listen();
          await cx.sleep(RELISTEN);
        }
      });
      return;
    }
    // mod.open shows the overlay mod.json describes: this reopens as the kept window.
    if (!p.kept) {
      cx.timer.after(0, () => {
        const id = openOverlay(WINDOW);
        if (p.overlay && p.overlay !== id) closeOverlay(p.overlay);
      });
      return;
    }
    this.name = `${RUN}-${++watched}`;
    watchers.set(this.name, this);
    // The agents here looked up now, ahead of the first to speak.
    cx.spawn(async () => this.lookAll(false));
    cx.spawn(async () => {
      try {
        this.known = await knownAgents();
        this.tell();
      } catch {}
    });
    cx.spawn(async (cx) => {
      for (;;) {
        if (!(await this.ask(cx))) await cx.sleep(RETRY);
      }
    });
  }

  // The card goes with the window, so a reload or a layout switch leaves none.
  async close() {
    this.hide();
    if (this.name) watchers.delete(this.name);
    this.tell();
    const socket = this.socket;
    this.socket = null;
    await socket?.close();
  }

  // Moves the card's cone with the voice, as woofer's `/level` sends it while
  // something sounds, until the socket ends or Herdr's window is out of sight:
  // then the cone goes silent.
  async listen() {
    if (herdrWindow()?.visible === false) return;
    const port = await speechPort();
    if (!port) return;
    let last = 0;
    const move = (next) => {
      if (next !== last) this.cone.set_props({ travel: next });
      last = next;
    };
    try {
      const socket = await WebSocket.connect(`ws://127.0.0.1:${port}/level`);
      this.socket = socket;
      while (herdrWindow()?.visible !== false) move(travel(JSON.parse(await socket.read()).level));
    } catch {}
    const socket = this.socket;
    this.socket = null;
    try {
      move(0);
      await socket?.close();
    } catch {}
  }

  // Wakes each card waiting for a change, to draw it again.
  tell() {
    const waiting = this.waiting;
    this.waiting = [];
    for (const wake of waiting) wake();
  }

  // Resolves at the next change.
  next() {
    return new Promise((wake) => this.waiting.push(wake));
  }

  // Primary label for the current speaker: space / tab first, falling back to
  // project folder or agent name.
  labels(s) {
    const a = s?.address ? agents().find((x) => x.address === s.address) : null;
    const where = a ? [a.space_name, a.tab_name].filter(Boolean).join(" / ") : s.project ?? "";
    const fallback = a?.program?.name || this.program(s.name)?.name || titled(s.name);
    return { a, label: where || fallback };
  }

  // Opens the card while someone speaks, and has it follow the window's corner;
  // closes it once nobody does.
  show(cx) {
    if (!this.shown) return this.hide();
    const { label } = this.labels(this.shown);
    const w = cardWidth(label);
    if (this.card && this.cardW === w) return;
    if (this.card) closeOverlay(this.card);
    this.open(w);
    if (this.following) return;
    this.following = cx.timer.every(FOLLOW_CORNER, () => {
      if (!this.shown) return;
      const at = corner(this.cardW);
      if (at && (at.x !== this.at?.x || at.y !== this.at?.y)) {
        closeOverlay(this.card);
        this.open(this.cardW);
      }
    });
  }

  // Opens the card `w` wide at the corner, or in the middle where the window can't be
  // measured.
  open(w) {
    this.cardW = w;
    this.at = corner(w);
    this.card = openOverlay({ mod: "woofer", kind: "window", frame: "none", width: w, height: HEIGHT, props: { card: this.name }, ...(this.at ? { at: this.at } : {}) });
  }

  hide() {
    this.following?.cancel();
    this.following = null;
    if (this.card) closeOverlay(this.card);
    this.card = null;
    this.cardW = null;
    this.at = null;
  }

  // Waits for woofer to say what it is doing, after the change it last said, and
  // shows it; false when it didn't say.
  async ask(cx) {
    const v = await now(this.n);
    this.n = v?.n ?? null;
    // Nobody, while you dictate: what agents say waits for it, and the menu bar
    // shows the dictation.
    const next = v?.dictating !== true && v?.speaker ? await this.place(v.speaker) : null;
    const key = JSON.stringify(next);
    if (key !== this.key) {
      this.key = key;
      this.shown = next;
      this.show(cx);
      this.tell();
    }
    // Any agent come since, looked up before it speaks: a change meanwhile is
    // still told, at once, by the next wait.
    await this.lookAll(false);
    return v !== null;
  }

  async place(v) {
    const name = String(v.name ?? "agent");
    const labelled = typeof v.label === "string" ? this.labelled(v.label) : null;
    const address = labelled ?? (typeof v.pid === "number" ? await this.find(v.pid) : null);
    if (address) return { address, name };
    const dir = [v.project, v.folder].find((d) => typeof d === "string");
    const project = dir ? dir.split(/[\\/]/).filter(Boolean).pop() : null;
    return { name, project: project ?? null };
  }

  // The agent whose address is `label`, as rig/t3, else the one whose address
  // ends with it after a slash, as rig/t3 for t3.
  labelled(label) {
    const all = agents();
    const hit = all.find((a) => a.address === label) ?? all.find((a) => a.address.endsWith(`/${label}`));
    return hit?.address ?? null;
  }

  // The agent here whose terminal runs `pid`, by its own process or the one in
  // front of it. Where terminals() lacks them, herdr-core was asked ahead, and is
  // asked again for every agent the first time a speaker matches none.
  async find(pid) {
    const here = agents().filter((a) => !a.address.includes("/"));
    const records = new Map(terminals().map((t) => [t.address, t]));
    const runs = (a) => (pids(records.get(a.address)) ?? this.pids.get(a.address) ?? []).includes(pid);
    let hit = here.find(runs);
    if (hit || this.looked.has(pid)) return hit?.address ?? null;
    this.looked.add(pid);
    await this.lookAll(true);
    hit = here.find(runs);
    return hit?.address ?? null;
  }

  // Asks herdr-core, all at once, for the processes of each agent here whose
  // terminal record lacks them: those not asked yet, or with `again` all of them.
  async lookAll(again) {
    const records = new Map(terminals().map((t) => [t.address, t]));
    const asked = agents().filter((a) => !a.address.includes("/") && !pids(records.get(a.address)) && (again || !this.pids.has(a.address)));
    const found = await Promise.all(asked.map((a) => lookup(a.address)));
    asked.forEach((a, i) => this.pids.set(a.address, found[i]));
  }

  // The program Herdr starts as `name`, as claude or claude-code, where it
  // knows one.
  program(name) {
    return this.known.find((p) => name === p.run?.[0] || name === p.key || name.startsWith(`${p.key}-`)) ?? null;
  }

  render(cx) {
    // The window that waits, and what mod.open opens, are empty.
    const w = this.from;
    const s = w?.shown;
    if (!s) return div();
    const { a, label } = w.labels(s);
    const t = theme();
    // The cone over its label, both centered.
    return v_flex()
      .id("woofer")
      .size_full()
      .px(12)
      .py(10)
      .gap(6)
      .items_center()
      .justify_center()
      .rounded(14)
      // It stays in its corner and is no handle to drag the window by.
      .on_mouse_down("left", (_e, cx) => cx.stop_propagation())
      .when(Boolean(a), (el) => el
        .cursor_pointer()
        .hover((st) => st.bg(alpha(t.hover, "bb")))
        .on_click(() => run("pane.focus", { pane: a.pane })))
      .child(this.cone)
      .child(h_flex()
        .max_w_full()
        .items_center()
        .justify_center()
        .px(8)
        .py(3)
        .rounded(6)
        .bg(t.background)
        .child(div().max_w_full().truncate().font_medium().text_size(11.5).line_height("14px").text_color(t.foreground).child(label)));
  }
}
