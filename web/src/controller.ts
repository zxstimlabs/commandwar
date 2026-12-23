// Ties the simulation worker, the map view and the HUD together, and turns mouse
// and keyboard input into commands.
import { provenance } from "./recon";
import { centredRank, Deployment } from "./deployment";
import type { Vec2 } from "./generated/Vec2";
import { layLine, occupied, snapDeployment, type Footprint, type LinePlan } from "./formation";
import { pressuredEdge, pressureText } from "./view/pressure";
import { PlanBook } from "./view/plan";
import { Council } from "./council";
import { Commanders } from "./commanders";
import type { BattleInfo } from "./generated/BattleInfo";
import type { Command } from "./generated/Command";
import type { Event } from "./generated/Event";
import type { Phase } from "./generated/Phase";
import type { Frame, FromWorker, SideSummary, ToWorker } from "./protocol";
import { Hud, type LogTone, type SelectionDetail } from "./hud";
import { BattleView, ContactTable, type Courier, ROUTING, UnitTable, guessedType } from "./view/battle";
import { terrainName } from "./view/terrain";
import { CampHands } from "./view/hands";
import { motionProgress, SPEEDS } from "./playback";

export class Controller {
  private readonly book?: PlanBook;
  private readonly council?: Council;
  private readonly commanders: Commanders;
  private readonly hands?: CampHands;
  private heldUnit?: number;
  private prev: UnitTable;
  private curr: UnitTable;
  private prevContacts: ContactTable;
  private contacts: ContactTable;
  /** Your blocks' places in `info.units`, by unit id. */
  private readonly typeKeys: string[];
  private readonly slotOf: Map<number, number>;
  private frameAt = performance.now();
  private tickFraction = 0;
  private readonly pressure = new Map<number, number>();
  private readonly enemyPressure = new Map<number, number>();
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
  private readonly deployment?: Deployment;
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
    // An empty first buffer makes the first frame its own interpolation source.
    const empty = new Float32Array();
    this.prev = this.curr = new UnitTable(empty, view.unitIdx, view.unitStride);
    this.prevContacts = this.contacts = new ContactTable(new Float32Array(), view.contactIdx, view.contactStride);
    // Older snapshots identify a friendly type by its display name.
    this.typeKeys = info.units.map(u => "type_key" in u && typeof u.type_key === "string" ? u.type_key
      : info.types.find(t => t.name === u.type_name)?.key ?? u.type_name);
    this.slotOf = new Map(info.units.map((u, k) => [u.id, k]));
    hud.onSpeed = (k) => this.setSpeed(k);
    hud.onPause = () => this.togglePause();
    hud.onBegin = () => this.begin();
    if (view.table) {
      if (view.table.hands && !spectate) this.hands = new CampHands(view, view.table.hands);
      const zoom = (factor: number) => view.zoomAt(view.app.screen.width / 2, view.app.screen.height / 2, factor);
      document.getElementById("zoom-in")!.onclick = () => zoom(1.25);
      document.getElementById("zoom-out")!.onclick = () => zoom(0.8);
      document.getElementById("fit-map")!.onclick = () => view.fit();
      document.getElementById("toggle-side")!.onclick = () => {
        this.setPanel(document.getElementById("app")!.classList.contains("wide"));
      };
      document.getElementById("left")!.onclick = () => this.rotateSelected(-Math.PI / 4);
      document.getElementById("right")!.onclick = () => this.rotateSelected(Math.PI / 4);
      document.getElementById("form")!.onclick = () => this.nextFormation();
    }
    this.commanders = new Commanders(info, viewer, leaderFields, spectate, (cmd) => this.send(cmd), () => {
      this.putAwayCompass();
      this.view.showLine();
      this.council?.show("commands");
      this.selected.clear();
      this.generalSelected = false;
      this.inspect = null;
    }, (text) => this.commandNews(text));
    if (view.table?.art.portraits && document.getElementById("app")!.classList.contains("rts")) {
      if (view.table.art.manual_deployment && !spectate) {
        this.deployment = new Deployment(info.units.length);
        view.waiting = this.deployment.waiting;
      }
      this.council = new Council(info, this.typeKeys, viewer, view.table.art, this.commanders, view, {
        pick: (slots, add) => this.pickBlocks(slots, add),
        general: () => this.pickGeneral(),
        hold: () => this.hold(),
        drill: (i, drill) => this.send({ type: "Drill", unit: info.units[i].id, drill }),
        lift: () => {
          if (!this.deployment || !this.deploying) return;
          for (const i of this.selected) {
            this.deployment.lift(i);
            if (this.curr.get(i, "drill")) this.send({ type: "Drill", unit: info.units[i].id, drill: null });
            this.send({ type: "Order", unit: info.units[i].id, order: { kind: "Hold" } });
            this.view.holds.delete(i);
          }
          this.pickBlocks([], false);
        },
        beforeOrder: () => this.putAwayCompass(),
      }, spectate);
    }
    if (view.table && !spectate) {
      this.book = new PlanBook(view, () => {
        this.view.showLine();
        this.cancelDrag();
        this.putAwayCompass();
        this.council?.aim();
        this.commanders.close();
        this.hover = this.hoverContact = null;
        this.hud.cursor("");
      });
      view.notes.addChild(this.book.layer);
    }
    this.bindInput();
    view.app.ticker.add(() => this.render());
    this.setSpeed(1);
  }

  private begin() {
    if (!this.deploying) return;
    if (this.view.waiting.size) {
      this.setPanel(true);
      this.pickBlocks([], false);
      return;
    }
    this.send({ type: "Ready" });
  }

  private get placing() {
    return this.view.waiting.size > 0 && [...this.selected].some(i => this.view.waiting.has(i));
  }

  private pickBlocks(slots: number[], add: boolean) {
    this.putAwayCompass();
    this.council?.show("troops");
    this.generalSelected = false;
    this.inspect = null;
    this.view.showLine();
    if (this.deployment) slots = this.deployment.pick(slots);
    const live = slots.filter(i => !this.curr.get(i, "gone"));
    if (add && this.placing !== this.view.waiting.has(live[0])) this.selected.clear();
    if (add) {
      const remove = live.every(i => this.selected.has(i));
      for (const i of live) {
        if (remove) this.selected.delete(i);
        else this.selected.add(i);
      }
    } else if (live.length > 1 && live.length < this.info.units.length &&
        [...this.selected].every(i => live.includes(i)) && (this.selected.size === 1 || this.selected.size === live.length)) {
      const current = this.selected.size === 1 ? live.indexOf([...this.selected][0]) : -1;
      this.selected = new Set(current + 1 < live.length ? [live[current + 1]] : live);
    } else this.selected = new Set(live);
  }

  private pickGeneral() {
    this.commanders.close();
    this.pickBlocks([], false);
    this.generalSelected = true;
  }

  private hold() {
    if (this.placing) return;
    if (this.book?.active) this.book.open(false);
    this.council?.aim();
    for (const i of this.selected) this.send({ type: "Order", unit: this.info.units[i].id, order: { kind: "Hold" } });
  }

  private get deploying() {
    return this.phase.phase === "Deployment";
  }

  private setPanel(open: boolean) {
    document.getElementById("app")!.classList.toggle("wide", !open);
    document.getElementById("toggle-side")!.setAttribute("aria-expanded", String(open));
    this.view.app.resize();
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
    if (command.type === "Order") {
      const slot = this.slotOf.get(command.unit);
      if (slot !== undefined) {
        this.view.destinations.delete(slot);
        if (command.order.kind === "Hold") this.view.holds.set(slot, performance.now());
        else this.view.holds.delete(slot);
      }
    }
    this.worker.postMessage({ type: "command", command } satisfies ToWorker);
  }

  private setSpeed(k: number) {
    if (SPEEDS[k] === undefined) return;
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
      case "drillSent": {
        const i = this.slotOf.get(msg.command.unit);
        if (i === undefined) break;
        this.council?.drills?.remember(i, msg.command.drill ?? null);
        const action = this.deploying ? (msg.command.drill ? "Drill armed" : "Drill cleared")
          : (msg.command.drill ? "Drill sent" : "Recall sent");
        this.hud.log(this.tick, `${this.name(msg.command.unit)} · ${action}.`, "quiet");
        break;
      }
      case "frame":
        this.onFrame(msg);
        if (!this.view.app.ticker.started) this.view.app.start();
        break;
      case "rejected":
        if (msg.command.type === "Order") this.forgetOrder(msg.command.unit);
        this.commandNews(`Can't do that: ${msg.reason}.`, "warn");
        break;
      case "error":
        this.hud.log(this.tick, `Simulation error: ${msg.message}`, "bad");
        break;
      case "ready":
        break;
    }
  }

  private forgetOrder(id: number) {
    const slot = this.slotOf.get(id);
    if (slot === undefined) return;
    this.view.holds.delete(slot);
    this.view.destinations.delete(slot);
  }

  private onFrame(f: Frame) {
    const stride = this.view.unitStride;
    const units = new UnitTable(f.units, this.view.unitIdx, stride);
    const contacts = new ContactTable(f.contacts, this.view.contactIdx, this.view.contactStride);
    // A repeated worker frame can refresh the UI or carry a new order.
    // Only a new simulation tick advances the motion endpoints in battle.
    const advance = f.tick !== this.tick || f.phase.phase !== "Battle" || this.deploying || this.curr.data.length !== f.units.length;
    if (advance) {
      this.prev = this.curr.data.length === f.units.length ? this.curr : units;
      this.prevContacts = this.contacts;
    }
    this.curr = units;
    this.contacts = contacts;
    this.view.estimates?.receive(f.estimates ?? [], contacts, f.phase.phase === "Battle");
    this.view.reported = f.estimates ?? [];
    if (this.hoverContact !== null && !contacts.has(this.hoverContact)) this.hoverContact = null;
    if (advance) {
      this.noticeContacts();
      this.noticeReports();
    }
    this.tickFraction = f.tickFraction;
    this.frameAt = performance.now();
    const ci = this.view.courierIdx;
    const cs = this.view.courierStride;
    this.couriers = [];
    for (let k = 0; k + cs <= f.couriers.length; k += cs) {
      const r = (i: number) => f.couriers[k + i];
      this.couriers.push({ x: r(ci.x), y: r(ci.y), unit: r(ci.unit), leader: r(ci.leader), order: r(ci.order), ox: r(ci.ox), oy: r(ci.oy), eta: r(ci.eta) });
    }
    this.generals = f.generals;
    if (this.draggingGeneral && this.generalDragTo) {
      this.generals[this.viewer * 3] = this.generalDragTo.x;
      this.generals[this.viewer * 3 + 1] = this.generalDragTo.y;
    }
    this.tick = f.tick;
    this.deployment?.confirm(i => ({ x: units.get(i, "x"), y: units.get(i, "y") }));
    if (this.view.table && !this.deployment && !this.layoutSet && f.phase.phase === "Deployment") {
      this.bindLayouts();
    }
    const wasDeploying = this.deploying;
    this.phase = f.phase;
    this.summary = f.summary;
    this.readEngagements(f.engagements);
    this.commanders.update(f.leaders, this.curr, this.tick, this.phase.phase);
    if (f.fog) this.view.setFog(this.ended ? null : f.fog);
    for (const e of f.events) {
      if ((e.type === "OrderNotSent" || e.type === "OrderLost" || e.type === "MessageCaptured") && e.unit !== null)
        this.forgetOrder(e.unit);
      this.describe(e);
    }
    for (const slot of this.view.holds.keys()) {
      if (this.curr.get(slot, "gone") || (this.curr.get(slot, "order") !== 0 && this.curr.get(slot, "eta") < 0))
        this.view.holds.delete(slot);
    }
    for (const [i, { pos }] of this.view.destinations) {
      if (this.curr.get(i, "gone") || (this.curr.get(i, "eta") < 0 &&
        (this.curr.get(i, "order") !== 1 || Math.hypot(this.curr.get(i, "ox") - pos.x, this.curr.get(i, "oy") - pos.y) > 1)))
        this.view.destinations.delete(i);
    }
    if (wasDeploying && !this.deploying) {
      this.cancelDrag();
      this.council?.aim();
      this.hands?.clear();
      this.book?.open(false);
      this.putAwayCompass();
    }
    // Drop selections of units that are gone.
    for (const i of this.selected) if (this.curr.get(i, "gone") > 0) this.selected.delete(i);
    if (this.inspect !== null && !this.contacts.has(this.inspect)) this.inspect = null;
    const selection = this.selectionDetails();
    this.council?.update(this.curr, this.selected, this.generalSelected, selection, this.summary[this.viewer], this.phase.phase, this.deploying ? this.deployment?.waiting : undefined);
    this.hud.update({
      tick: this.tick,
      phase: this.phase,
      summary: this.summary,
      viewer: this.viewer,
      selection,
      portraits: this.view.table?.art.portraits,
    });
  }

  /** One of your blocks, by unit id. */
  private name(id: number) {
    const k = this.slotOf.get(id);
    return k === undefined ? "an enemy block" : this.info.units[k].name;
  }

  /** Index by friendly slot and observed contact ID separately. A single
   * friendly block can be the target of several enemy melee links. */
  private readEngagements(rows: Uint32Array) {
    this.pressure.clear();
    this.enemyPressure.clear();
    const u = this.curr, c = this.contacts;
    for (let j = 0; j < rows.length; j += 3) {
      const slot = this.slotOf.get(rows[j]), id = rows[j + 1], kind = rows[j + 2];
      if (slot === undefined || u.get(slot, "gone") || u.get(slot, "by") >= 0 ||
          !c.has(id) || !c.get(id, "sight") || c.get(id, "lost")) continue;
      if (kind === 0) {
        const dx = c.get(id, "x") - u.get(slot, "x"), dy = c.get(id, "y") - u.get(slot, "y");
        const unit = this.info.units[slot], enemy = this.info.types[c.get(id, "type")];
        const form = this.info.formations[u.get(slot, "form")];
        const opposing = this.info.formations[c.get(id, "form")];
        const edge = pressuredEdge(u.get(slot, "fx"), u.get(slot, "fy"), dx, dy,
          unit.frontage * (form?.frontage ?? 1), unit.depth * (form?.depth ?? 1));
        const other = pressuredEdge(c.get(id, "fx"), c.get(id, "fy"), -dx, -dy,
          (enemy?.frontage ?? 0) * (opposing?.frontage ?? 1), (enemy?.depth ?? 0) * (opposing?.depth ?? 1));
        this.pressure.set(slot, (this.pressure.get(slot) ?? 0) | edge);
        this.enemyPressure.set(id, (this.enemyPressure.get(id) ?? 0) | other);
        continue;
      }
      // The simulation has confirmed a charge. Use only the type the viewer
      // can identify to decide whether it warrants a heavy impact.
      const friendly = kind === 1;
      const own = this.info.units[slot];
      const type = this.info.types[c.get(id, "type")];
      if (!friendly && (!type || c.get(id, "conf") < .8)) continue;
      const tags = friendly ? own.tags : type.tags;
      const shock = this.view.table?.art.markers?.shock_tags;
      if (!shock?.some(tag => tags.includes(tag))) continue;
      this.view.charge(slot, id, friendly);
      const enemy = guessedType(this.info, c.get(id, "type"), c.get(id, "conf")).toLowerCase();
      this.hud.log(this.tick, friendly ? `${own.name} charges the enemy ${enemy}.` :
        `${own.name} takes a charge from enemy ${enemy}.`, friendly ? "info" : "warn");
    }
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
      case "HookStopped":
        console.warn("Pack hook stopped", e.pack, e.why);
        break;
      case "DrillReported":
        if (e.side === this.viewer) log(`${this.name(e.unit)} · Drill ${e.fired ? "executed" : "cleared"} (reported).`, e.fired ? "good" : "quiet");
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
    return [...this.selected].slice(0, this.council ? undefined : 6).map((i) => {
      const u = this.info.units[i];
      const x = t.get(i, "x");
      const y = t.get(i, "y");
      const order = t.get(i, "order");
      const target = t.get(i, "target");
      const drillCourier = this.couriers.find(c => c.unit === i && c.order === 6);
      const courier = drillCourier ?? this.couriers.find(c => c.unit === i);
      const contact = (id: number) => (this.contacts.has(id) ? `the enemy ${guessedType(this.info, this.contacts.get(id, "type"), this.contacts.get(id, "conf")).toLowerCase()}` : "the enemy");
      return {
        own: true,
        commander: this.info.leaders[t.get(i, "cmd")]?.name ?? this.view.table?.art.commanders[this.viewer] ?? "General",
        name: u.name,
        type: u.type_name,
        typeKey: this.typeKeys[i],
        men: t.get(i, "men"),
        start: u.start_men,
        morale: t.get(i, "morale"),
        state: t.get(i, "state"),
        order: this.view.waiting.has(i) ? "Awaiting deployment" : order === 1 ? "Marching" : order === 2 ? `Attacking ${contact(target)}` : order === 0 ? "Holding" : "",
        drill: t.get(i, "drill"),
        sendingDrill: !!drillCourier,
        courier: courier ? mmss(courier.eta) : null,
        firing: t.get(i, "fire") >= 0 ? contact(t.get(i, "fire")) : null,
        melee: t.get(i, "melee") >= 0 || this.pressure.has(i),
        pressure: pressureText(this.pressure.get(i) ?? 0),
        terrain: this.view.waiting.has(i) ? "" : terrainName(this.info.map, x, y),
        elevation: t.get(i, "elev"),
        formation: this.info.formations[t.get(i, "form")]?.name ?? null,
        disorder: t.get(i, "disorder"),
        fatigue: t.get(i, "fatigue"),
        routed: t.get(i, "routed"),
        weapon: u.weapon,
        ammo: u.ammo !== null && t.get(i, "ammo") >= 0 ? { left: t.get(i, "ammo") * u.ammo, full: u.ammo } : null,
        armor: u.armor,
        intel: null,
        news: this.view.waiting.has(i) ? "Choose a position on the map." : t.get(i, "by") < 0 ? "In your sight." : `Reported ${mmss(t.get(i, "age"))} ago, by ${this.info.links[t.get(i, "by")]?.name.toLowerCase() ?? "messenger"}.`,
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
      typeKey: type?.key ?? "",
      men: (c.get(id, "lo") + c.get(id, "hi")) / 2,
      start: type?.men ?? 0,
      morale: -1,
      state: c.get(id, "state"),
      order: "",
      courier: null,
      firing: null,
      melee: this.enemyPressure.has(id),
      pressure: pressureText(this.enemyPressure.get(id) ?? 0),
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
        source: provenance(c.get(id, "src"), c.get(id, "age"), c.get(id, "arrived")),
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
    if (this.keys.size && !this.line && !this.book?.writing) {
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
      rate: SPEEDS[this.speed],
      pressure: this.pressure,
      enemyPressure: this.enemyPressure,
      alpha: this.deploying || this.ended ? 1 :
        motionProgress(SPEEDS[this.speed], this.tickFraction, performance.now() - this.frameAt, this.paused),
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
    this.council?.drills?.draw();
    this.hands?.draw(this.deploying && !this.book?.active && !this.line && !this.paused && !this.panning && !this.box && !this.draggingGeneral
      && !this.selected.size && !this.generalSelected && !this.view.camp?.ruler.active && this.commanders.map.selected === null);
  }

  // -------------------------------------------------------------------- input

  private ownGeneral() {
    const k = this.viewer * 3;
    return { x: this.generals[k] ?? 0, y: this.generals[k + 1] ?? 0 };
  }

  private nearGeneral(wx: number, wy: number) {
    const g = this.ownGeneral();
    return this.view.generalAt(wx - g.x, wy - g.y);
  }

  private ownUnitAt(wx: number, wy: number) {
    return this.view.unitAt(this.curr, wx, wy);
  }

  private contactAt(wx: number, wy: number) {
    return this.view.contactAt(this.contacts, wx, wy);
  }

  private line?: {
    start: Vec2; end: Vec2; plan?: LinePlan; shift: boolean; flip: boolean; step: number;
    button: number; slots: Set<number>; deploying: boolean;
  };

  private footprint(slot: number, form = this.curr.get(slot, "form")): Footprint {
    return {
      slot, form, pos: { x: this.curr.get(slot, "x"), y: this.curr.get(slot, "y") },
      facing: { x: this.curr.get(slot, "fx"), y: this.curr.get(slot, "fy") },
      width: this.view.unitWidth(slot, this.curr.get(slot, "men"), form),
      depth: this.view.unitDepth(slot, form),
    };
  }

  private fixedExcept(slots: ReadonlySet<number>) {
    const fixed: Footprint[] = [];
    for (let i = 0; i < this.info.units.length; i++) {
      if (!slots.has(i) && !this.view.waiting.has(i) && !this.curr.get(i, "gone")) fixed.push(this.footprint(i));
    }
    return fixed;
  }

  private previewLine(tap?: Vec2) {
    const line = this.line;
    if (!line) return;
    const { start, end, slots, deploying } = line;
    const units: Footprint[] = [], fixed: Footprint[] = [];
    this.info.units.forEach((unit, slot) => {
      if (this.curr.get(slot, "gone")) return;
      const inLine = slots.has(slot);
      if (!inLine && (!deploying || this.view.waiting.has(slot))) return;
      let form = this.curr.get(slot, "form");
      const known = unit.formations;
      if (inLine && known.length && line.step) {
        form = known[((known.indexOf(form) + line.step) % known.length + known.length) % known.length];
      }
      const unitFoot = this.footprint(slot, form);
      if (this.view.waiting.has(slot)) unitFoot.pos = start;
      (inLine ? units : fixed).push(unitFoot);
    });
    const zone = deploying ? this.info.sides[this.viewer].deploy_zone :
      { min: { x: 0, y: 0 }, max: { x: this.info.map.width, y: this.info.map.height } };
    const rank = tap ? centredRank(tap, units) : { start, end };
    const plan = layLine(rank.start, rank.end, units, zone, fixed, line.flip, line.shift);
    if (!deploying && plan.error) plan.error = "Outside the field";
    line.plan = plan;
    this.view.showLine(plan);
    const forms = [...new Set(units.map(u => this.info.formations[u.form]?.name))].join(" / ");
    this.hud.cursor(plan.error ?? [
      deploying ? "Deploy" : "March by courier", forms, Math.round(plan.length) + " m",
      plan.rows + (plan.rows === 1 ? " row" : " rows"), Math.round(plan.gap) + " m gap",
      "Wheel to form · X to flip",
    ].join(" · "));
  }

  private finishLine(p: Vec2) {
    const line = this.line!;
    if (line.plan) {
      line.end = p;
      this.previewLine();
    }
    else if (this.placing) this.previewLine(line.start);
    this.line = undefined;
    this.view.showLine();
    this.view.app.canvas.style.cursor = "default";
    this.hud.cursor("");
    if (this.ended || line.deploying !== this.deploying) return;
    if (!line.plan) return this.giveOrder(line.start.x, line.start.y);
    const plan = line.plan;
    if (plan.error) return this.hud.cursor(plan.error);
    for (const { slot, form, pos, facing, width } of plan.places) {
      const unit = this.info.units[slot].id;
      if (this.curr.get(slot, "form") !== form) this.send({ type: "Form", unit, formation: form });
      if (this.deploying) {
        this.deployment?.place(slot, pos);
        this.send({ type: "Deploy", unit, pos, facing });
      } else {
        this.send({ type: "Order", unit, order: { kind: "Move", to: pos, facing } });
        this.view.destinations.set(slot, { pos, facing, width });
      }
    }
    if (this.deploying) {
      this.view.settle(plan);
      if (this.placing) this.selected.clear();
      this.hands?.place(plan.places[0].pos, plan.places.length > 2 ? plan.places.at(-1)?.pos : undefined);
    }
  }

  private bindInput() {
    const el = this.view.app.canvas;
    if (this.hands) {
      for (const event of ["pointermove", "pointerdown", "wheel", "keydown"]) {
        window.addEventListener(event, () => this.hands?.interrupt(), { passive: true });
      }
    }
    el.addEventListener("contextmenu", (e) => e.preventDefault());
    el.addEventListener("pointerdown", (e) => this.pointerDown(e));
    window.addEventListener("pointermove", (e) => this.pointerMove(e));
    window.addEventListener("pointerup", (e) => this.pointerUp(e));
    window.addEventListener("pointercancel", () => this.cancelDrag());
    el.addEventListener(
      "wheel",
      (e) => {
        e.preventDefault();
        if (this.line?.plan) {
          this.line.step += Math.sign(e.deltaY);
          this.previewLine();
          return;
        }
        if (this.book?.writing) return;
        const r = el.getBoundingClientRect();
        const factor = Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0015));
        this.view.zoomAt(e.clientX - r.left, e.clientY - r.top, factor);
      },
      { passive: false },
    );
    window.addEventListener("keydown", (e) => this.keyDown(e));
    window.addEventListener("keyup", (e) => {
      this.keys.delete(e.key.toLowerCase());
      if (e.key === "Shift" && this.line?.plan) { this.line.shift = false; this.previewLine(); }
    });
    window.addEventListener("blur", () => { this.keys.clear(); this.cancelDrag(); });
  }

  private cancelDrag() {
    if (this.line) {
      this.line = undefined;
      this.view.showLine();
      this.hud.cursor("");
      this.view.app.canvas.style.cursor = "default";
    }
    if (this.placing) this.view.showLine();
    if (this.council?.drills?.active) this.council.drills.close();
    if (this.book?.active && !this.book.writing) this.book.cancel();
    this.hands?.release();
    this.heldUnit = undefined;
    this.dragging.clear();
    this.draggingGeneral = false;
    this.generalDragTo = null;
    this.panning = null;
    this.box = null;
  }

  private local(e: PointerEvent) {
    const r = this.view.app.canvas.getBoundingClientRect();
    const sx = e.clientX - r.left;
    const sy = e.clientY - r.top;
    return { sx, sy, ...this.view.toWorld(sx, sy) };
  }

  private putAwayCompass() {
    if (this.book?.active) this.book.open(false);
    const ruler = this.view.camp?.ruler;
    if (!ruler?.active) return;
    ruler.toggle();
    this.hud.cursor("");
    this.view.app.canvas.style.cursor = "default";
  }

  private pointerDown(e: PointerEvent) {
    const p = this.local(e);
    if (this.line) return;
    if (this.council?.drills?.active) return this.council.drills.down(p, e.button);
    if (this.book?.active && e.button !== 1) {
      if (e.button === 2) this.book.open(false);
      else if (e.button === 0) this.book.down(p);
      return;
    }
    if (this.council?.target && (e.button === 0 || e.button === 2)) {
      if (e.button === 2) this.council.aim();
      else this.panning = { x: p.sx, y: p.sy, moved: false };
      return;
    }
    if (this.view.camp?.ruler.active && (e.button === 0 || e.button === 2)) {
      if (e.button === 2) this.putAwayCompass();
      else this.panning = { x: p.sx, y: p.sy, moved: false };
      return;
    }
    if (this.placing && !e.altKey && (e.button === 0 || e.button === 2)) {
      this.line = { start: p, end: p, slots: new Set(this.selected), deploying: true,
        flip: false, step: 0, shift: false, button: e.button };
      return;
    }
    if (!this.ended && !this.spectate && e.button === 0) {
      const slot = this.view.commanderAt(p.sx, p.sy);
      if (slot >= 0) {
        if (document.getElementById("app")!.classList.contains("wide")) this.setPanel(true);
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
      if (this.view.table && !this.ended && !this.spectate && this.selected.size && !this.generalSelected && !this.panning) {
        this.line = { start: p, end: p, slots: new Set(this.selected), deploying: this.deploying,
          flip: false, step: 0, shift: e.shiftKey, button: e.button };
      } else this.giveOrder(p.x, p.y);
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
      this.inspect = null;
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
        this.heldUnit = this.selected.has(own) ? own : undefined;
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
    const mark = this.view.estimates?.at(p.x, p.y);
    if (mark && !e.shiftKey && !e.altKey && !this.spectate) {
      this.hud.cursor("");
      if (document.getElementById("app")!.classList.contains("wide")) this.setPanel(true);
      if (this.deploying && mark.report !== undefined) this.council?.report(mark.report);
      else if (this.info.leaders.length) this.commanders.draftScreen(p);
      return;
    }
    if (e.shiftKey || (this.view.table && e.pointerType === "mouse" && !e.altKey &&
        p.x >= 0 && p.y >= 0 && p.x <= this.info.map.width && p.y <= this.info.map.height && !this.view.camp?.hint(p))) {
      if (!e.shiftKey) this.selected.clear();
      this.inspect = null;
      this.box = { x0: p.sx, y0: p.sy, x1: p.sx, y1: p.sy };
    } else this.panning = { x: p.sx, y: p.sy, moved: false };
  }

  private pointerMove(e: PointerEvent) {
    const p = this.local(e);
    if (this.council?.drills?.active) {
      this.hud.cursor("");
      return this.council.drills.move(p);
    }
    if (this.line) {
      const line = this.line;
      if (line.plan || Math.hypot(p.x - line.start.x, p.y - line.start.y) * this.view.zoom >= 6) {
        line.end = p;
        line.shift = e.shiftKey;
        this.hover = this.hoverContact = null;
        this.view.app.canvas.style.cursor = "crosshair";
        this.previewLine();
      }
      return;
    }
    if (this.book?.active && !this.panning) {
      this.book.move(p);
      return;
    }
    if (this.placing && !this.view.camp?.ruler.active && !this.panning) {
      this.hover = this.hoverContact = null;
      if (e.target === this.view.app.canvas && !e.altKey) {
        this.view.app.canvas.style.cursor = "crosshair";
        this.line = { start: p, end: p, slots: new Set(this.selected), deploying: true,
          flip: false, step: 0, shift: false, button: 0 };
        this.previewLine(p);
        this.line = undefined;
      } else {
        this.view.showLine();
        this.hud.cursor("");
      }
      return;
    }
    const camp = this.view.camp;
    const measuring = camp?.ruler.active;
    this.hover = measuring ? null : this.ownUnitAt(p.x, p.y);
    this.hoverContact = !measuring && this.hover === null ? this.contactAt(p.x, p.y) : null;
    const flag = this.view.commanderAt(p.sx, p.sy) >= 0;
    const token = this.hover !== null || this.hoverContact !== null || this.nearGeneral(p.x, p.y);
    const directive = this.commanders.map.selected !== null;
    const free = !directive && !flag && !token && !this.dragging.size && !this.draggingGeneral && !this.box;
    const hint = camp?.hint((measuring || free) && e.target === this.view.app.canvas ? p : undefined);
    const mark = free && !measuring ? this.view.estimates?.at(p.x, p.y) : undefined;
    this.view.app.canvas.style.cursor = measuring ? "crosshair" : flag ? "pointer"
      : directive ? "crosshair" : hint || token || mark ? "pointer" : "default";
    if (hint) this.hud.cursor(hint);
    else if (mark) {
      const label = this.view.table?.art.fog?.labels[mark.tag] ?? "Troops";
      const action = this.deploying && mark.report !== undefined ? "Read report"
        : this.info.leaders.length ? "Click to draft a screen" : "";
      const when = mark.source;
      this.hud.cursor([label, mark.stale ? "Old report" : "Strength unknown", when,
        !this.spectate && action].filter(Boolean).join(" · "));
    }
    else if (p.x >= 0 && p.y >= 0 && p.x <= this.info.map.width && p.y <= this.info.map.height) {
      const g = this.ownGeneral();
      const unit = this.hover !== null ? this.info.units[this.hover].name
        : this.hoverContact !== null ? this.contactDetail(this.hoverContact).name : "";
      this.hud.cursor(
        `${unit ? unit + " · " : ""}${terrainName(this.info.map, p.x, p.y)} · elevation ${this.view.heights.at(p.x, p.y).toFixed(0)} m · ${(Math.hypot(p.x - g.x, p.y - g.y) / 1000).toFixed(2)} km from your general`,
      );
    } else this.hud.cursor("");
    if (this.draggingGeneral) {
      const to = this.generalDragTo = clampRect(p, this.info.sides[this.viewer].deploy_zone);
      this.hands?.grip(to);
      this.generals[this.viewer * 3] = to.x;
      this.generals[this.viewer * 3 + 1] = to.y;
      return;
    }
    if (this.dragging.size && this.panning) {
      const start = this.view.toWorld(this.panning.x, this.panning.y);
      const dx = p.x - start.x;
      const dy = p.y - start.y;
      if (Math.hypot(p.sx - this.panning.x, p.sy - this.panning.y) > 3) this.panning.moved = true;
      const zone = this.info.sides[this.viewer].deploy_zone;
      const slots = new Set(this.dragging.keys());
      const group = [...slots].map(i => this.footprint(i));
      const offset = this.view.table
        ? snapDeployment(group, this.fixedExcept(slots), zone, { x: dx, y: dy })
        : { x: dx, y: dy };
      if (!offset) return this.hud.cursor("No room here · move the line into open ground");
      if (Math.hypot(dx - offset.x, dy - offset.y) > .1) this.hud.cursor("Keeping formation spacing");
      for (const u of group) {
        const pos = clampRect({ x: u.pos.x + offset.x, y: u.pos.y + offset.y }, zone);
        this.dragging.set(u.slot, pos);
        if (u.slot === this.heldUnit && this.panning.moved) this.hands?.grip(pos);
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
    if (this.council?.drills?.active) return this.council.drills.up(this.local(e));
    if (this.line) {
      if (e.button === this.line.button) this.finishLine(this.local(e));
      return;
    }
    if (this.book?.active && !this.panning) {
      if (e.button === 0) this.book.up(this.local(e));
      return;
    }
    this.hands?.release();
    this.heldUnit = undefined;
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
        for (const [i, pos] of this.dragging) {
          this.send({ type: "Deploy", unit: this.info.units[i].id, pos });
        }
      }
      // Keep the preview until the sim confirms, to avoid a flicker back.
      const done = new Map(this.dragging);
      setTimeout(() => {
        for (const [i, pos] of done) if (this.dragging.get(i) === pos) this.dragging.delete(i);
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
        if (this.view.waiting.has(i) || this.curr.get(i, "gone") > 0) continue;
        const { x, y } = this.view.table ? this.view.displayedUnit(i)
          : { x: this.curr.get(i, "x"), y: this.curr.get(i, "y") };
        if (x >= a.x && x <= z.x && y >= a.y && y <= z.y) this.selected.add(i);
      }
      this.generalSelected = false;
      return;
    }
    if (this.panning && !this.panning.moved && e.button === 0) {
      const p = this.local(e);
      const target = this.council?.target;
      if (target) {
        this.panning = null;
        if (p.x < 0 || p.y < 0 || p.x > this.info.map.width || p.y > this.info.map.height) return;
        if (target === "attack" && this.contactAt(p.x, p.y) === null) return this.hud.cursor("Attack requires an identified formation.");
        this.giveOrder(p.x, p.y, target === "march");
        this.council?.aim();
        return;
      }
      if (this.commanders.map.selected !== null) this.commanders.point(p);
      else if (this.view.camp?.click(p)) {
        this.panning = null;
        this.pointerMove(e);
        return;
      }
      this.selected.clear();
      this.generalSelected = false;
      this.inspect = null;
    }
    this.panning = null;
  }

  /** Right click: send the selected units (or the general) somewhere. */
  private giveOrder(wx: number, wy: number, moveOnly = false) {
    if (this.ended) return;
    const m = this.info.map;
    if (this.generalSelected) {
      this.send({ type: "MoveGeneral", to: clampRect({ x: wx, y: wy }, { min: { x: 0, y: 0 }, max: { x: m.width, y: m.height } }) });
      return;
    }
    if (this.selected.size === 0) return;
    const enemy = moveOnly ? null : this.contactAt(wx, wy);
    if (enemy === null && !moveOnly && this.view.estimates?.at(wx, wy)) {
      return this.hud.cursor("Unconfirmed sighting · Use Move to approach the area.");
    }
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
    if (e.target instanceof Element && e.target.closest("dialog")) return;
    if (this.council?.drills?.active) {
      if (e.key === "Escape") this.council.drills.close();
      else if (e.key === " " && !(e.target instanceof Element && e.target.closest("input,select,button"))) {
        e.preventDefault();
        this.togglePause();
      }
      return;
    }
    if (e.target instanceof HTMLButtonElement && e.target.closest("#reports") && e.key === " ") return;
    if (this.book?.writing) {
      if (e.key === "Escape") this.book.cancel();
      return;
    }
    if (this.line) {
      if (e.key === "Escape") this.cancelDrag();
      else if (this.line.plan && (e.key === "Shift" || e.key.toLowerCase() === "x")) {
        if (e.key === "Shift") this.line.shift = true;
        else if (!e.repeat) this.line.flip = !this.line.flip;
        this.previewLine();
      }
      e.preventDefault();
      return;
    }
    if (this.book && !(e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement)) {
      if (e.key.toLowerCase() === "p" && !e.metaKey && !e.ctrlKey && !e.repeat) {
        this.book.open(!this.book.active);
        return;
      }
      if (this.book.active) {
        if (e.key === "Escape") this.book.open(false);
        if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "z") { e.preventDefault(); this.book.back(); }
        return;
      }
    }
    if (e.key === "Escape" && this.council?.target) return this.council.aim();
    if (e.key === "Escape" && this.view.camp?.ruler.active) return this.putAwayCompass();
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
      case "5":
        this.setSpeed(Number(k) - 1);
        break;
      case "h":
        this.hold();
        break;
      case "r":
        this.nextFormation();
        break;
      case "g":
        this.pickGeneral();
        break;
      case "f":
        this.view.fit();
        break;
      case "escape":
        this.view.showLine();
        this.hud.cursor("");
        this.selected.clear();
        this.generalSelected = false;
        this.inspect = null;
        break;
      case "enter":
        this.begin();
        break;
      case "q":
      case "e":
        if (this.deploying && !this.placing) this.rotateSelected(k === "q" ? -Math.PI / 4 : Math.PI / 4);
        break;
    }
  }

  /** Each selected unit takes up the next formation its type knows. */
  private nextFormation() {
    const fixed = this.view.table && this.deploying && !this.placing ? this.fixedExcept(this.selected) : undefined;
    const attempts = Math.max(1, ...[...this.selected].map(i => this.info.units[i].formations.length - 1));
    for (let step = 1; step <= attempts; step++) {
      const changes = [...this.selected].map(i => {
        const known = this.info.units[i].formations;
        const now = known.indexOf(this.curr.get(i, "form"));
        return this.footprint(i, known.length > 1 ? known[(now + step) % known.length] : undefined);
      });
      if (fixed && occupied(changes, fixed)) continue;
      for (const { slot, form } of changes) {
        if (form !== this.curr.get(slot, "form")) this.send({ type: "Form", unit: this.info.units[slot].id, formation: form });
      }
      return;
    }
    this.hud.cursor("No room to re-form · spread the line first");
  }

  private layoutSet = false;

  /** Snapshot only the first friendly picture. Templates issue ordinary commands. */
  private bindLayouts() {
    this.layoutSet = true;
    const start = this.curr;
    const zone = this.info.sides[this.viewer].deploy_zone;
    const center = (zone.min.x + zone.max.x) / 2;
    const general = this.ownGeneral();
    const preset = this.view.table?.art.compact;
    const arrange = (compact: boolean) => {
      if (!this.deploying) return;
      this.send({ type: "MoveGeneral", to: general });
      let flank: { x: number; y: number } | undefined;
      this.info.units.forEach((u, i) => {
        const x = start.get(i, "x");
        const fixed = preset?.keep_tags.some(tag => u.tags.includes(tag));
        const factor = compact && preset && !fixed ? preset.width : 1;
        const pos = { x: center + (x - center) * factor, y: start.get(i, "y") };
        if (!fixed && (!flank || pos.x < flank.x)) flank = pos;
        const facing = { x: start.get(i, "fx"), y: start.get(i, "fy") };
        this.send({ type: "Deploy", unit: u.id, pos, facing });
        if (u.formations.length) this.send({ type: "Form", unit: u.id, formation: u.formations[0] });
      });
      if (flank) this.hands?.point(flank);
    };
    document.getElementById("original")!.onclick = () => arrange(false);
    document.getElementById("compact")!.onclick = () => arrange(true);
  }

  private rotateSelected(angle: number) {
    const c = Math.cos(angle);
    const s = Math.sin(angle);
    const turned = [...this.selected].map(i => {
      const u = this.footprint(i);
      const { x, y } = u.facing;
      return { ...u, facing: { x: x * c - y * s, y: x * s + y * c } };
    });
    if (this.view.table && occupied(turned, this.fixedExcept(this.selected))) {
      this.hud.cursor("No room to turn · move into open ground or draw a new line");
      return;
    }
    for (const { slot, pos, facing } of turned) {
      this.send({ type: "Deploy", unit: this.info.units[slot].id, pos, facing });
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
