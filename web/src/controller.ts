// Ties the simulation worker, the map view and the HUD together, and turns mouse
// and keyboard input into commands.
import { Commanders } from "./commanders";
import type { BattleInfo } from "./generated/BattleInfo";
import type { Command } from "./generated/Command";
import type { Event } from "./generated/Event";
import type { Phase } from "./generated/Phase";
import type { Frame, FromWorker, SideSummary, ToWorker } from "./protocol";
import { Hud, type LogTone, type SelectionDetail } from "./hud";
import { BattleView, ContactTable, type Courier, ROUTING, UnitTable, guessedType } from "./view/battle";
import { terrainName } from "./view/terrain";

/** Battle seconds per real second for each speed setting. */
export const SPEEDS = [5, 10, 20, 40];
const FRAME_MS = 50;

export class Controller {
  private readonly commanders: Commanders;
  private prev: UnitTable;
  private curr: UnitTable;
  private prevContacts: ContactTable;
  private contacts: ContactTable;
  /** Your blocks' places in `info.units`, by unit id. */
  private readonly slotOf: Map<number, number>;
  private frameAt = performance.now();
  private couriers: Courier[] = [];
  private generals: Float32Array = new Float32Array();
  private tick = 0;
  private phase: Phase = { phase: "Deployment" };
  private summary: SideSummary[] = [];
  private speed = 1;
  private paused = false;

  private selected = new Set<number>();
  private generalSelected = false;
  /** An enemy contact clicked on, by contact id. */
  private inspect: number | null = null;
  private hover: number | null = null;
  private hoverContact: number | null = null;
  private dragging = new Map<number, { x: number; y: number }>();
  private draggingGeneral = false;
  private box: { x0: number; y0: number; x1: number; y1: number } | null = null;
  private panning: { x: number; y: number; moved: boolean } | null = null;
  private keys = new Set<string>();

  constructor(
    private readonly view: BattleView,
    private readonly worker: Worker,
    private readonly info: BattleInfo,
    private readonly viewer: number,
    private readonly hud: Hud,
    leaderFields: string[],
    private readonly spectate: boolean,
  ) {
    const empty = new Float32Array(info.units.length * view.unitStride);
    this.prev = this.curr = new UnitTable(empty, view.unitIdx, view.unitStride);
    this.prevContacts = this.contacts = new ContactTable(new Float32Array(), view.contactIdx, view.contactStride);
    this.slotOf = new Map(info.units.map((u, k) => [u.id, k]));
    hud.onSpeed = (k) => this.setSpeed(k);
    hud.onPause = () => this.togglePause();
    hud.onBegin = () => this.send({ type: "Ready" });
    if (view.table) {
      document.getElementById("left")!.onclick = () => this.rotateSelected(-Math.PI / 4);
      document.getElementById("right")!.onclick = () => this.rotateSelected(Math.PI / 4);
      document.getElementById("form")!.onclick = () => this.nextFormation();
    }
    this.commanders = new Commanders(info, viewer, leaderFields, spectate, (cmd) => this.send(cmd), () => {
      this.selected.clear();
      this.generalSelected = false;
      this.inspect = null;
    }, (text) => this.commandNews(text));
    this.bindInput();
    view.app.ticker.add(() => this.render());
    this.setSpeed(1);
  }

  private get deploying() {
    return this.phase.phase === "Deployment";
  }

  private get ended() {
    return this.phase.phase === "Ended";
  }

  private commandNews(text: string, tone: LogTone = "info") {
    this.hud.log(this.tick, text, tone);
    this.commanders.news(text);
  }

  send(command: Command) {
    if (this.spectate) return;
    this.worker.postMessage({ type: "command", command } satisfies ToWorker);
  }

  private setSpeed(k: number) {
    this.speed = k;
    this.paused = false;
    this.pushSpeed();
  }

  private togglePause() {
    this.paused = !this.paused;
    this.pushSpeed();
  }

  private pushSpeed() {
    this.worker.postMessage({ type: "speed", ticksPerSecond: this.paused ? 0 : SPEEDS[this.speed] } satisfies ToWorker);
    this.hud.setSpeed(this.speed, this.paused);
  }

  onMessage(msg: FromWorker) {
    switch (msg.type) {
      case "frame":
        this.onFrame(msg);
        break;
      case "rejected":
        this.commandNews(`Can't do that: ${msg.reason}.`, "warn");
        break;
      case "error":
        this.hud.log(this.tick, `Simulation error: ${msg.message}`, "bad");
        break;
      case "ready":
        break;
    }
  }

  private onFrame(f: Frame) {
    const stride = this.view.unitStride;
    this.prev = this.curr.data.length === f.units.length ? this.curr : new UnitTable(f.units, this.view.unitIdx, stride);
    this.curr = new UnitTable(f.units, this.view.unitIdx, stride);
    this.prevContacts = this.contacts;
    this.contacts = new ContactTable(f.contacts, this.view.contactIdx, this.view.contactStride);
    this.noticeContacts();
    this.noticeReports();
    this.frameAt = performance.now();
    const ci = this.view.courierIdx;
    const cs = this.view.courierStride;
    this.couriers = [];
    for (let k = 0; k + cs <= f.couriers.length; k += cs) {
      const r = (i: number) => f.couriers[k + i];
      this.couriers.push({ x: r(ci.x), y: r(ci.y), unit: r(ci.unit), leader: r(ci.leader), order: r(ci.order), ox: r(ci.ox), oy: r(ci.oy), eta: r(ci.eta) });
    }
    this.generals = f.generals;
    this.tick = f.tick;
    if (this.view.table && !this.layoutSet && f.phase.phase === "Deployment") {
      this.bindLayouts();
    }
    const wasDeploying = this.deploying;
    this.phase = f.phase;
    this.summary = f.summary;
    this.commanders.update(f.leaders, this.curr, this.tick, this.phase.phase);
    if (f.fog) this.view.setFog(this.ended ? null : f.fog);
    for (const e of f.events) this.describe(e);
    if (wasDeploying && !this.deploying) this.dragging.clear();
    // Drop selections of units that are gone.
    for (const i of this.selected) if (this.curr.get(i, "gone") > 0) this.selected.delete(i);
    if (this.inspect !== null && !this.contacts.has(this.inspect)) this.inspect = null;
    this.hud.update({
      tick: this.tick,
      phase: this.phase,
      summary: this.summary,
      viewer: this.viewer,
      selection: this.selectionDetails(),
    });
  }

  /** One of your blocks, by unit id. */
  private name(id: number) {
    const k = this.slotOf.get(id);
    return k === undefined ? "an enemy block" : this.info.units[k].name;
  }

  /** Logs what can be seen happening to enemy contacts in sight. */
  private noticeContacts() {
    const was = this.prevContacts;
    const now = this.contacts;
    for (const id of now.ids()) {
      if (!was.has(id) || now.get(id, "sight") === 0) continue;
      const who = `Enemy ${guessedType(this.info, now.get(id, "type"), now.get(id, "conf")).toLowerCase()}`;
      const [from, to] = [was.get(id, "state"), now.get(id, "state")];
      if (to === ROUTING && from !== ROUTING) this.hud.log(this.tick, `${who} breaks and runs!`, "good");
      else if (from === ROUTING && to !== ROUTING) this.hud.log(this.tick, `${who} rallies.`, "warn");
    }
  }

  /** Logs the news in reports from your blocks, and what you see yourself. */
  private noticeReports() {
    const was = this.prev;
    const now = this.curr;
    if (was === now || this.deploying) return;
    for (let i = 0; i < this.info.units.length; i++) {
      const who = this.info.units[i].name;
      const gone = now.get(i, "gone");
      if (gone > 0 && was.get(i, "gone") === 0) {
        this.hud.log(this.tick, gone === 2 ? `${who} has fled the field.` : `${who} has been shattered.`, "bad");
        continue;
      }
      const [from, to] = [was.get(i, "state"), now.get(i, "state")];
      if (to === ROUTING && from !== ROUTING) this.hud.log(this.tick, `${who} breaks and runs!`, "bad");
      else if (from === ROUTING && to !== ROUTING) this.hud.log(this.tick, `${who} rallies.`, "good");
      else if (to === 2 && from < 2) this.hud.log(this.tick, `${who} is wavering.`, "warn");
      if (now.get(i, "melee") >= 0 && was.get(i, "melee") < 0) this.hud.log(this.tick, `${who} is fighting hand to hand.`, "warn");
    }
  }

  /** Turns the events the sim lets this side know into log lines. */
  private describe(e: Event) {
    const t = this.tick;
    const log = (text: string, tone: LogTone = "info") => this.hud.log(t, text, tone);
    switch (e.type) {
      case "SideReady":
        if (e.side !== this.viewer) log("The enemy is in position.");
        break;
      case "BattleStarted":
        log("The battle begins.", "info");
        break;
      case "DirectiveSent":
      case "DirectiveNotSent":
      case "DirectiveAcknowledged":
      case "DirectiveReceived":
      case "DirectiveStarted": {
        if (e.side !== this.viewer) break;
        const who = this.info.leaders.find((l) => l.id === e.leader)?.name ?? "Commander";
        switch (e.type) {
          case "DirectiveSent":
            this.commandNews(`${who} · directive sent by ${this.info.links[e.link].name}, ETA ${mmss(e.eta)}.`);
            break;
          case "DirectiveNotSent": this.commandNews(`${who} is out of reach. Directive not sent.`, "warn"); break;
          case "DirectiveAcknowledged": this.commandNews(`${who} acknowledged the directive.`, "good"); break;
          case "DirectiveReceived": this.commandNews(`${who} received the directive.`); break;
          case "DirectiveStarted": this.commandNews(`${who} started the directive.`); break;
        }
        break;
      }
      case "SignalGiven":
        if (e.side === this.viewer) this.commandNews(`Signal given · ${this.info.signals[e.signal].name}.`);
        break;
      case "OrderSent": {
        if (e.side !== this.viewer) break;
        const link = this.info.links[e.link];
        const how = link.instant ? `Signalled ${this.name(e.unit)} by ${link.name.toLowerCase()}` : `${link.name} sent to ${this.name(e.unit)}`;
        log(`${how}: arrives in ${mmss(e.eta)}.`, "quiet");
        break;
      }
      case "OrderNotSent":
        if (e.side === this.viewer) log(`No way to reach ${this.name(e.unit)}: out of range, out of sight or jammed.`, "warn");
        break;
      case "OrderAcknowledged":
        log(`${this.name(e.unit)} reports: orders received.`, "quiet");
        break;
      case "UnitLost":
        // Only the enemy's: yours come in reports.
        log(e.reason === "Fled" ? "An enemy block has fled the field." : "An enemy block has been shattered.", "good");
        break;
      case "BattleEnded": {
        const result = e.winner === null ? "The battle is drawn." : e.winner === this.viewer ? "Victory!" : "Defeat.";
        log(result, e.winner === this.viewer ? "good" : e.winner === null ? "info" : "bad");
        this.hud.showEnd(e.winner, e.reason, this.viewer, this.summary);
        this.selected.clear();
        break;
      }
    }
  }

  private selectionDetails(): SelectionDetail[] {
    const t = this.curr;
    if (this.selected.size === 0 && this.inspect !== null) return [this.contactDetail(this.inspect)];
    return [...this.selected].slice(0, 6).map((i) => {
      const u = this.info.units[i];
      const x = t.get(i, "x");
      const y = t.get(i, "y");
      const order = t.get(i, "order");
      const target = t.get(i, "target");
      const courier = this.couriers.find((c) => c.unit === i);
      const contact = (id: number) => (this.contacts.has(id) ? `the enemy ${guessedType(this.info, this.contacts.get(id, "type"), this.contacts.get(id, "conf")).toLowerCase()}` : "the enemy");
      return {
        own: true,
        commander: this.info.leaders[t.get(i, "cmd")]?.name ?? this.view.table?.art.commanders[this.viewer] ?? "General",
        name: u.name,
        type: u.type_name,
        men: t.get(i, "men"),
        start: u.start_men,
        morale: t.get(i, "morale"),
        state: t.get(i, "state"),
        order: order === 1 ? "Marching" : order === 2 ? `Attacking ${contact(target)}` : order === 0 ? "Holding" : "",
        courier: courier ? mmss(courier.eta) : null,
        firing: t.get(i, "fire") >= 0 ? contact(t.get(i, "fire")) : null,
        melee: t.get(i, "melee") >= 0,
        terrain: terrainName(this.info.map, x, y),
        elevation: t.get(i, "elev"),
        formation: this.info.formations[t.get(i, "form")]?.name ?? null,
        disorder: t.get(i, "disorder"),
        fatigue: t.get(i, "fatigue"),
        routed: t.get(i, "routed"),
        weapon: u.weapon,
        ammo: u.ammo !== null && t.get(i, "ammo") >= 0 ? { left: t.get(i, "ammo") * u.ammo, full: u.ammo } : null,
        armor: u.armor,
        intel: null,
        news: t.get(i, "by") < 0 ? "In your sight." : `Reported ${mmss(t.get(i, "age"))} ago, by ${this.info.links[t.get(i, "by")]?.name.toLowerCase() ?? "messenger"}.`,
      };
    });
  }

  /** What your side believes about one enemy contact. */
  private contactDetail(id: number): SelectionDetail {
    const c = this.contacts;
    const x = c.get(id, "x");
    const y = c.get(id, "y");
    const type = this.info.types[c.get(id, "type")];
    return {
      own: false,
      name: `Enemy ${guessedType(this.info, c.get(id, "type"), c.get(id, "conf")).toLowerCase()}`,
      type: type?.name ?? "Unknown troops",
      men: (c.get(id, "lo") + c.get(id, "hi")) / 2,
      start: type?.men ?? 0,
      morale: -1,
      state: c.get(id, "state"),
      order: "",
      courier: null,
      firing: null,
      melee: false,
      terrain: terrainName(this.info.map, x, y),
      elevation: this.view.heights.at(x, y),
      formation: this.info.formations[c.get(id, "form")]?.name ?? null,
      disorder: -1,
      fatigue: -1,
      routed: 0,
      weapon: null,
      ammo: null,
      armor: 0,
      news: null,
      intel: {
        low: c.get(id, "lo"),
        high: c.get(id, "hi"),
        age: c.get(id, "age"),
        error: c.get(id, "err"),
        inSight: c.get(id, "sight") > 0,
        lost: c.get(id, "lost") > 0,
        sure: c.get(id, "conf") >= 0.8,
      },
    };
  }

  // ---------------------------------------------------------------- rendering

  private render() {
    if (this.keys.size) {
      const v = 12;
      const dx = (this.keys.has("a") || this.keys.has("arrowleft") ? v : 0) - (this.keys.has("d") || this.keys.has("arrowright") ? v : 0);
      const dy = (this.keys.has("w") || this.keys.has("arrowup") ? v : 0) - (this.keys.has("s") || this.keys.has("arrowdown") ? v : 0);
      if (dx || dy) this.view.pan(dx, dy);
    }
    this.view.draw({
      prev: this.prev,
      curr: this.curr,
      prevContacts: this.prevContacts,
      contacts: this.contacts,
      alpha: Math.min(1, (performance.now() - this.frameAt) / FRAME_MS),
      couriers: this.couriers,
      commands: this.commanders.map,
      generals: this.generals,
      tick: this.tick,
      deploying: this.deploying,
      paused: this.paused,
      ended: this.ended,
      selected: this.selected,
      generalSelected: this.generalSelected,
      hover: this.hover,
      hoverContact: this.hoverContact,
      inspectContact: this.selected.size === 0 ? this.inspect : null,
      dragging: this.dragging,
      box: this.box,
    });
  }

  // -------------------------------------------------------------------- input

  private ownGeneral() {
    const k = this.viewer * 3;
    return { x: this.generals[k] ?? 0, y: this.generals[k + 1] ?? 0 };
  }

  private nearGeneral(wx: number, wy: number) {
    const g = this.ownGeneral();
    return Math.hypot(g.x - wx, g.y - wy) < 14 / this.view.zoom;
  }

  private ownUnitAt(wx: number, wy: number) {
    return this.view.unitAt(this.curr, wx, wy);
  }

  private contactAt(wx: number, wy: number) {
    return this.view.contactAt(this.contacts, wx, wy);
  }

  private bindInput() {
    const el = this.view.app.canvas;
    el.addEventListener("contextmenu", (e) => e.preventDefault());
    el.addEventListener("pointerdown", (e) => this.pointerDown(e));
    window.addEventListener("pointermove", (e) => this.pointerMove(e));
    window.addEventListener("pointerup", (e) => this.pointerUp(e));
    el.addEventListener(
      "wheel",
      (e) => {
        e.preventDefault();
        const r = el.getBoundingClientRect();
        const factor = Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0015));
        this.view.zoomAt(e.clientX - r.left, e.clientY - r.top, factor);
      },
      { passive: false },
    );
    window.addEventListener("keydown", (e) => this.keyDown(e));
    window.addEventListener("keyup", (e) => this.keys.delete(e.key.toLowerCase()));
    window.addEventListener("blur", () => this.keys.clear());
  }

  private local(e: PointerEvent) {
    const r = this.view.app.canvas.getBoundingClientRect();
    const sx = e.clientX - r.left;
    const sy = e.clientY - r.top;
    return { sx, sy, ...this.view.toWorld(sx, sy) };
  }

  private pointerDown(e: PointerEvent) {
    const p = this.local(e);
    if (!this.ended && !this.spectate && e.button === 0) {
      const slot = this.view.commanderAt(p.sx, p.sy);
      if (slot >= 0) {
        this.commanders.select(slot);
        return;
      }
    }
    if (this.commanders.map.selected !== null && (e.button === 0 || e.button === 2)) {
      if (e.button === 2) this.commanders.point(p);
      else this.panning = { x: p.sx, y: p.sy, moved: false };
      return;
    }
    if (e.button === 2) {
      this.giveOrder(p.x, p.y);
      return;
    }
    if (e.button === 1) {
      this.panning = { x: p.sx, y: p.sy, moved: true };
      return;
    }
    if (e.button !== 0 || this.ended) {
      this.panning = { x: p.sx, y: p.sy, moved: false };
      return;
    }
    if (this.nearGeneral(p.x, p.y)) {
      this.generalSelected = true;
      this.selected.clear();
      this.inspect = null;
      if (this.deploying) this.draggingGeneral = true;
      return;
    }
    const own = this.ownUnitAt(p.x, p.y);
    if (own !== null) {
      this.generalSelected = false;
      this.inspect = null;
      if (e.shiftKey) {
        if (this.selected.has(own)) this.selected.delete(own);
        else this.selected.add(own);
      } else if (!this.selected.has(own)) {
        this.selected = new Set([own]);
      }
      if (this.deploying) {
        for (const i of this.selected) {
          this.dragging.set(i, { x: this.curr.get(i, "x"), y: this.curr.get(i, "y") });
        }
        this.panning = { x: p.sx, y: p.sy, moved: false };
      }
      return;
    }
    const enemy = this.contactAt(p.x, p.y);
    if (enemy !== null && !e.shiftKey) {
      this.inspect = enemy;
      this.selected.clear();
      this.generalSelected = false;
      return;
    }
    if (e.shiftKey) this.box = { x0: p.sx, y0: p.sy, x1: p.sx, y1: p.sy };
    else this.panning = { x: p.sx, y: p.sy, moved: false };
  }

  private pointerMove(e: PointerEvent) {
    const p = this.local(e);
    this.hover = this.ownUnitAt(p.x, p.y);
    this.hoverContact = this.hover === null ? this.contactAt(p.x, p.y) : null;
    this.view.app.canvas.style.cursor = this.view.commanderAt(p.sx, p.sy) >= 0 ? "pointer"
      : this.commanders.map.selected !== null ? "crosshair" : this.hover !== null || this.hoverContact !== null || this.nearGeneral(p.x, p.y) ? "pointer" : "default";
    if (p.x >= 0 && p.y >= 0 && p.x <= this.info.map.width && p.y <= this.info.map.height) {
      const g = this.ownGeneral();
      this.hud.cursor(
        `${terrainName(this.info.map, p.x, p.y)} · elevation ${this.view.heights.at(p.x, p.y).toFixed(0)} m · ${(Math.hypot(p.x - g.x, p.y - g.y) / 1000).toFixed(2)} km from your general`,
      );
    } else this.hud.cursor("");
    if (this.draggingGeneral) {
      this.generalDragTo = { x: p.x, y: p.y };
      this.generals[this.viewer * 3] = p.x;
      this.generals[this.viewer * 3 + 1] = p.y;
      return;
    }
    if (this.dragging.size && this.panning) {
      const start = this.view.toWorld(this.panning.x, this.panning.y);
      const dx = p.x - start.x;
      const dy = p.y - start.y;
      if (Math.hypot(p.sx - this.panning.x, p.sy - this.panning.y) > 3) this.panning.moved = true;
      for (const i of this.dragging.keys()) {
        this.dragging.set(i, { x: this.curr.get(i, "x") + dx, y: this.curr.get(i, "y") + dy });
      }
      return;
    }
    if (this.box) {
      this.box.x1 = p.sx;
      this.box.y1 = p.sy;
      return;
    }
    if (this.panning) {
      const dx = p.sx - this.panning.x;
      const dy = p.sy - this.panning.y;
      if (Math.abs(dx) + Math.abs(dy) > 2) this.panning.moved = true;
      if (this.panning.moved) {
        this.view.pan(dx, dy);
        this.panning.x = p.sx;
        this.panning.y = p.sy;
      }
    }
  }

  private generalDragTo: { x: number; y: number } | null = null;

  private pointerUp(e: PointerEvent) {
    if (this.draggingGeneral) {
      this.draggingGeneral = false;
      if (this.generalDragTo) {
        const zone = this.info.sides[this.viewer].deploy_zone;
        const to = clampRect(this.generalDragTo, zone);
        this.send({ type: "MoveGeneral", to });
        this.generalDragTo = null;
      }
      return;
    }
    if (this.dragging.size) {
      if (this.panning?.moved) {
        const zone = this.info.sides[this.viewer].deploy_zone;
        for (const [i, pos] of this.dragging) {
          this.send({ type: "Deploy", unit: this.info.units[i].id, pos: clampRect(pos, zone) });
        }
      }
      // Keep the preview until the sim confirms, to avoid a flicker back.
      const done = new Map(this.dragging);
      setTimeout(() => {
        for (const i of done.keys()) this.dragging.delete(i);
      }, 120);
      this.panning = null;
      return;
    }
    if (this.box) {
      const b = this.box;
      this.box = null;
      const a = this.view.toWorld(Math.min(b.x0, b.x1), Math.min(b.y0, b.y1));
      const z = this.view.toWorld(Math.max(b.x0, b.x1), Math.max(b.y0, b.y1));
      for (let i = 0; i < this.info.units.length; i++) {
        if (this.curr.get(i, "gone") > 0) continue;
        const x = this.curr.get(i, "x");
        const y = this.curr.get(i, "y");
        if (x >= a.x && x <= z.x && y >= a.y && y <= z.y) this.selected.add(i);
      }
      this.generalSelected = false;
      return;
    }
    if (this.panning && !this.panning.moved && e.button === 0) {
      if (this.commanders.map.selected !== null) this.commanders.point(this.local(e));
      this.selected.clear();
      this.generalSelected = false;
      this.inspect = null;
    }
    this.panning = null;
  }

  /** Right click: send the selected units (or the general) somewhere. */
  private giveOrder(wx: number, wy: number) {
    if (this.ended) return;
    const m = this.info.map;
    if (this.generalSelected) {
      this.send({ type: "MoveGeneral", to: clampRect({ x: wx, y: wy }, { min: { x: 0, y: 0 }, max: { x: m.width, y: m.height } }) });
      return;
    }
    if (this.selected.size === 0) return;
    const enemy = this.contactAt(wx, wy);
    if (enemy !== null) {
      for (const i of this.selected) this.send({ type: "Order", unit: this.info.units[i].id, order: { kind: "Attack", target: enemy } });
      return;
    }
    // Keep the group's shape: each unit keeps its offset from the group's centre.
    let cx = 0;
    let cy = 0;
    for (const i of this.selected) {
      cx += this.curr.get(i, "x");
      cy += this.curr.get(i, "y");
    }
    cx /= this.selected.size;
    cy /= this.selected.size;
    for (const i of this.selected) {
      const to = {
        x: Math.min(Math.max(wx + this.curr.get(i, "x") - cx, 0), m.width),
        y: Math.min(Math.max(wy + this.curr.get(i, "y") - cy, 0), m.height),
      };
      this.send({ type: "Order", unit: this.info.units[i].id, order: { kind: "Move", to } });
    }
  }

  private keyDown(e: KeyboardEvent) {
    if (e.key === "Escape") this.commanders.close();
    if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement) return;
    if (this.commanders.map.selected !== null && e.key === "Enter") return;
    if (e.target instanceof HTMLButtonElement && e.key === "Enter") return;
    const k = e.key.toLowerCase();
    if (["w", "a", "s", "d", "arrowup", "arrowdown", "arrowleft", "arrowright"].includes(k)) {
      this.keys.add(k);
      e.preventDefault();
      return;
    }
    switch (k) {
      case " ":
        e.preventDefault();
        this.togglePause();
        break;
      case "1":
      case "2":
      case "3":
      case "4":
        this.setSpeed(Number(k) - 1);
        break;
      case "h":
        for (const i of this.selected) this.send({ type: "Order", unit: this.info.units[i].id, order: { kind: "Hold" } });
        break;
      case "r":
        this.nextFormation();
        break;
      case "g":
        this.commanders.close();
        this.selected.clear();
        this.generalSelected = true;
        break;
      case "f":
        this.view.fit();
        break;
      case "escape":
        this.selected.clear();
        this.generalSelected = false;
        this.inspect = null;
        break;
      case "enter":
        if (this.deploying) this.send({ type: "Ready" });
        break;
      case "q":
      case "e":
        if (this.deploying) this.rotateSelected(k === "q" ? -Math.PI / 4 : Math.PI / 4);
        break;
    }
  }

  /** Each selected unit takes up the next formation its type knows. */
  private nextFormation() {
    for (const i of this.selected) {
      const known = this.info.units[i].formations;
      if (known.length < 2) continue;
      const now = known.indexOf(this.curr.get(i, "form"));
      this.send({ type: "Form", unit: this.info.units[i].id, formation: known[(now + 1) % known.length] });
    }
  }

  private layoutSet = false;

  /** Snapshot only the first friendly picture. Templates issue ordinary commands. */
  private bindLayouts() {
    this.layoutSet = true;
    const start = this.curr;
    const zone = this.info.sides[this.viewer].deploy_zone;
    const center = (zone.min.x + zone.max.x) / 2;
    const general = this.ownGeneral();
    const arrange = (compact: boolean) => {
      if (!this.deploying) return;
      this.send({ type: "MoveGeneral", to: general });
      this.info.units.forEach((u, i) => {
        const x = start.get(i, "x");
        const pos = { x: compact && !u.tags.includes("mounted") ? center + (x - center) * 0.7 : x, y: start.get(i, "y") };
        const facing = { x: start.get(i, "fx"), y: start.get(i, "fy") };
        this.send({ type: "Deploy", unit: u.id, pos, facing });
        if (u.formations.length) this.send({ type: "Form", unit: u.id, formation: u.formations[0] });
      });
    };
    document.getElementById("original")!.onclick = () => arrange(false);
    document.getElementById("compact")!.onclick = () => arrange(true);
  }

  private rotateSelected(angle: number) {
    const c = Math.cos(angle);
    const s = Math.sin(angle);
    for (const i of this.selected) {
      const fx = this.curr.get(i, "fx");
      const fy = this.curr.get(i, "fy");
      this.send({
        type: "Deploy",
        unit: this.info.units[i].id,
        pos: { x: this.curr.get(i, "x"), y: this.curr.get(i, "y") },
        facing: { x: fx * c - fy * s, y: fx * s + fy * c },
      });
    }
  }
}

export function mmss(secs: number): string {
  const s = Math.max(0, Math.round(secs));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

function clampRect(p: { x: number; y: number }, r: { min: { x: number; y: number }; max: { x: number; y: number } }) {
  return { x: Math.min(Math.max(p.x, r.min.x), r.max.x), y: Math.min(Math.max(p.y, r.min.y), r.max.y) };
}
