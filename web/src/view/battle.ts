// The battle map: a camera over the terrain, with your blocks, enemy contacts,
// couriers, orders, fire and fog drawn on top. It only draws; input and HUD live
// elsewhere. It is shown only your side's picture: enemies are contacts, judged
// from a distance and aging once out of sight.
import { Application, Container, Graphics, Sprite, Text, Texture } from "pixi.js";
import { Clashes, piece } from "./pieces";
import type { CommandMap } from "../commanders";
import type { Table } from "./table";
import type { BattleInfo } from "../generated/BattleInfo";
import { fieldIndex } from "../protocol";
import { FOG_SCALE, FogCanvas, Heights, TERRAIN_MPP, paintTerrain } from "./terrain";

export const UNIT_FIELDS = [
  "x", "y", "fx", "fy", "men", "morale", "state", "gone",
  "order", "ox", "oy", "target", "eta", "fire", "melee", "elev", "routed", "ammo", "form",
  "disorder", "fatigue", "age", "by", "cmd",
] as const;
export const CONTACT_FIELDS = [
  "id", "side", "x", "y", "fx", "fy", "err", "type", "conf", "lo", "hi", "state", "form", "age", "sight", "lost", "fire",
] as const;
export const COURIER_FIELDS = ["x", "y", "unit", "leader", "order", "ox", "oy", "eta"] as const;
export type UnitField = (typeof UNIT_FIELDS)[number];
export type CourierField = (typeof COURIER_FIELDS)[number];
export type ContactField = (typeof CONTACT_FIELDS)[number];

export const STATE_NAMES = ["Steady", "Shaken", "Wavering", "Routing"] as const;
export const ROUTING = 3;

/** One frame of per-unit state from the simulation. */
export class UnitTable {
  constructor(
    readonly data: Float32Array,
    readonly idx: Record<UnitField, number>,
    /** Fields per unit row. */
    readonly stride: number,
  ) {}
  get(i: number, f: UnitField): number {
    return this.data[i * this.stride + this.idx[f]];
  }
}

/** One frame of the enemy contacts in your picture, looked up by contact id. */
export class ContactTable {
  private readonly rows = new Map<number, number>();
  constructor(
    readonly data: Float32Array,
    readonly idx: Record<ContactField, number>,
    readonly stride: number,
  ) {
    for (let r = 0; r + stride <= data.length; r += stride) this.rows.set(data[r + idx.id], r);
  }
  ids(): IterableIterator<number> {
    return this.rows.keys();
  }
  has(id: number): boolean {
    return this.rows.has(id);
  }
  get(id: number, f: ContactField): number {
    const r = this.rows.get(id);
    return r === undefined ? NaN : this.data[r + this.idx[f]];
  }
}

/** A contact's type as judged, with a question mark when unsure. */
export function guessedType(info: BattleInfo, type: number, conf: number): string {
  return `${info.types[type]?.name ?? "Unknown troops"}${conf < 0.8 ? "?" : ""}`;
}

export interface Courier {
  x: number;
  y: number;
  unit: number;
  leader: number;
  order: number;
  ox: number;
  oy: number;
  eta: number;
}

export interface DrawState {
  prev: UnitTable;
  curr: UnitTable;
  prevContacts: ContactTable;
  contacts: ContactTable;
  /** 0..1 between prev and curr. */
  alpha: number;
  couriers: Courier[];
  commands: CommandMap;
  generals: Float32Array;
  tick: number;
  deploying: boolean;
  paused: boolean;
  ended: boolean;
  selected: Set<number>;
  generalSelected: boolean;
  hover: number | null;
  hoverContact: number | null;
  inspectContact: number | null;
  /** Deployment drag: unit id → preview position. */
  dragging: Map<number, { x: number; y: number }>;
  box: { x0: number; y0: number; x1: number; y1: number } | null;
}

const hex = (s: string) => parseInt(s.replace("#", ""), 16);

function lighten(c: number, t: number): number {
  const r = (c >> 16) & 255;
  const g = (c >> 8) & 255;
  const b = c & 255;
  const f = (v: number) => Math.round(v + (255 - v) * t);
  return (f(r) << 16) | (f(g) << 8) | f(b);
}

function dashLine(g: Graphics, x1: number, y1: number, x2: number, y2: number, dash: number, gap: number) {
  const len = Math.hypot(x2 - x1, y2 - y1);
  if (len === 0) return;
  const ux = (x2 - x1) / len;
  const uy = (y2 - y1) / len;
  for (let d = 0; d < len; d += dash + gap) {
    const e = Math.min(d + dash, len);
    g.moveTo(x1 + ux * d, y1 + uy * d).lineTo(x1 + ux * e, y1 + uy * e);
  }
}

class UnitSprite {
  readonly body = new Container();
  private readonly outlines = new Graphics();
  readonly label: Container = new Container();
  private readonly name: Text;
  private readonly bar = new Graphics();
  private key = "";
  private token?: Sprite;

  constructor(
    text: string,
    readonly tags: string[],
    readonly color: number,
    readonly own: boolean,
    table?: Table,
  ) {
    this.body.addChild(this.outlines);
    if (table) {
      this.token = piece(table.art, tags, color);
      this.body.addChild(this.token);
    }
    this.name = new Text({
      text,
      style: { fontFamily: "system-ui, sans-serif", fontSize: 11, fill: table ? 0xffffff : 0x1b1d22,
        stroke: table ? { color: 0x281d13, width: 3 } : undefined, fontWeight: own ? "600" : "400" },
      resolution: 2,
    });
    this.name.anchor.set(0.5, 0);
    this.label.addChild(this.name, this.bar);
  }

  /** Picking follows the displayed piece even as it turns and recoils. */
  pick(x: number, y: number, slop: number) {
    const b = this.body;
    if (!this.token || !b.visible) return Infinity;
    return hit(x, y, b.x, b.y, Math.sin(b.rotation), -Math.cos(b.rotation),
      this.token.width * 0.375 * b.scale.x + slop, this.token.height * 0.2375 * b.scale.y + slop);
  }

  private anchor?: { x: number; y: number };
  private heading?: number;
  private scale = 1;

  place(x: number, y: number, angle: number, scale: number, blend: number) {
    // Observations can arrive several ticks apart. Ease the last few metres
    // between reports, but don't draw a fictitious march across a blind spot.
    if (!this.anchor || Math.hypot(this.anchor.x - x, this.anchor.y - y) > 80) this.anchor = { x, y };
    this.anchor.x += (x - this.anchor.x) * blend;
    this.anchor.y += (y - this.anchor.y) * blend;
    this.body.position.set(this.anchor.x, this.anchor.y);
    const delta = angle - (this.heading ?? angle);
    // Shortest rotation even when facing crosses the -π/π seam.
    this.heading = (this.heading ?? angle) + Math.atan2(Math.sin(delta), Math.cos(delta)) * blend;
    this.body.rotation = this.heading;
    this.scale += (scale - this.scale) * blend;
    this.body.scale.set(this.scale, Math.sqrt(this.scale));
  }

  draw(widthM: number, depthM: number, state: number, selected: boolean, melee: boolean, morale: number) {
    const key = `${Math.round(widthM)}|${Math.round(depthM)}|${state}|${selected}|${melee}|${Math.round(morale * 20)}`;
    if (key === this.key) return;
    this.key = key;
    const g = this.outlines;
    const w = widthM;
    const d = depthM;
    const routing = state === ROUTING;
    g.clear();
    if (selected) {
      g.rect(-w / 2 - 6, -d / 2 - 6, w + 12, d + 12).stroke({ width: this.token ? 7 : 1.5, color: 0xffffff, pixelLine: false, alpha: 0.95 });
    }
    if (this.token) {
      this.token.width = w * 320 / 240;
      this.token.height = d * 160 / 76;
      this.token.tint = routing ? 0x988577 : state === 2 ? 0xffafa0 : 0xffffff;
      if (state || melee) {
        g.roundRect(-w / 2 - 4, -d / 2 - 4, w + 8, d + 8, 6)
          .stroke({ width: 6, color: melee ? 0xff962f : state === 1 ? 0xffda4d : 0xc9160d });
      }
    } else {
      this.drawFlat(w, d, state, melee, routing);
    }
    this.bar.clear();
    if (this.own && morale >= 0) {
      const bw = 34;
      const col = state === 0 ? 0x3c8d40 : state === 1 ? 0xc9a227 : state === 2 ? 0xd9731f : 0xc0392b;
      this.bar.rect(-bw / 2, 15, bw, 3).fill({ color: 0x000000, alpha: 0.25 });
      this.bar.rect(-bw / 2, 15, bw * Math.max(0, Math.min(1, morale)), 3).fill(col);
    }
  }

  private drawFlat(w: number, d: number, state: number, melee: boolean, routing: boolean) {
    const g = this.outlines;
    const fill = this.own ? this.color : lighten(this.color, 0.1);
    g.rect(-w / 2, -d / 2, w, d).fill({ color: fill, alpha: routing ? 0.35 : state === 2 ? 0.65 : 0.92 });
    g.rect(-w / 2, -d / 2, w, d).stroke({ width: 1, color: melee ? 0xd62020 : 0x15171b, pixelLine: !melee, alpha: 0.9 });
    if (melee) g.rect(-w / 2, -d / 2, w, d).stroke({ width: 4, color: 0xd62020, alpha: 0.8 });
    // Front edge: shows which way the unit faces.
    g.rect(-w / 2, -d / 2, w, Math.max(3, d * 0.2)).fill({ color: 0x15171b, alpha: routing ? 0.3 : 0.75 });
    // Map symbol.
    const s = { width: 1, color: 0xf4f1e8, pixelLine: true, alpha: routing ? 0.5 : 0.95 };
    const sx = Math.min(w, d * 2.2) / 2;
    const sy = d / 2 - 1;
    // NATO-style symbols chosen by the block's tags, until War Packs bring their own art.
    if (this.tags.includes("artillery")) {
      g.circle(0, 2, Math.min(d, w) * 0.22).fill({ color: 0xf4f1e8, alpha: routing ? 0.5 : 0.95 });
    } else if (this.tags.includes("mounted")) {
      g.moveTo(-sx, sy).lineTo(sx, -sy + 3).stroke(s);
    } else {
      g.moveTo(-sx, -sy + 3).lineTo(sx, sy).moveTo(-sx, sy).lineTo(sx, -sy + 3).stroke(s);
    }
  }
}

export class BattleView {
  readonly app: Application;
  readonly world = new Container();
  readonly heights: Heights;
  zoom = 1;
  tx = 0;
  ty = 0;

  private readonly clashes = new Clashes();
  private readonly zones = new Graphics();
  private readonly fogCanvas: FogCanvas;
  private readonly fogTexture: Texture;
  private readonly fogSprite: Sprite;
  private readonly orders = new Graphics();
  private readonly fire = new Graphics();
  private readonly unitLayer = new Container();
  private readonly markers = new Graphics();
  private readonly labelLayer = new Container();
  private readonly screen = new Graphics();
  private readonly flags = new Graphics();
  private readonly flagNumbers: Text[];
  private readonly sprites: UnitSprite[];
  private readonly colors: number[];
  /** Enemy contacts by id, redrawn when their judged type changes. */
  private readonly contactSprites = new Map<number, { sprite: UnitSprite; type: number; conf: boolean }>();
  /** Areas of uncertainty around contacts out of sight. */
  private readonly doubt = new Graphics();
  readonly unitIdx: Record<UnitField, number>;
  readonly contactIdx: Record<ContactField, number>;
  readonly courierIdx: Record<CourierField, number>;
  /** Floats per row in the worker's buffers. */
  readonly unitStride: number;
  readonly contactStride: number;
  readonly courierStride: number;

  private constructor(
    app: Application,
    readonly info: BattleInfo,
    readonly viewer: number,
    unitFields: string[],
    contactFields: string[],
    courierFields: string[],
    readonly table?: Table,
  ) {
    this.app = app;
    this.unitIdx = fieldIndex(unitFields, UNIT_FIELDS);
    this.contactIdx = fieldIndex(contactFields, CONTACT_FIELDS);
    this.courierIdx = fieldIndex(courierFields, COURIER_FIELDS);
    this.unitStride = unitFields.length;
    this.contactStride = contactFields.length;
    this.courierStride = courierFields.length;
    this.heights = new Heights(info.map);
    this.colors = info.sides.map((s) => hex(s.color));

    const terrain = new Sprite(Texture.from(table?.paper ?? paintTerrain(info.map, this.heights)));
    if (table) {
      terrain.width = info.map.width;
      terrain.height = info.map.height;
      const shadow = new Graphics();
      for (let d = 0; d < 32; d += 4) {
        shadow.rect(-d, 13 - d, info.map.width + d * 2, info.map.height + d * 2).fill({ color: 0x100500, alpha: 0.16 });
      }
      this.world.addChild(shadow);
    } else terrain.scale.set(TERRAIN_MPP);

    this.fogCanvas = new FogCanvas(info.map);
    this.fogCanvas.update(null);
    this.fogTexture = Texture.from(this.fogCanvas.canvas);
    this.fogSprite = new Sprite(this.fogTexture);
    this.fogSprite.scale.set(info.map.cell / FOG_SCALE);

    this.sprites = info.units.map((u) => {
      const s = new UnitSprite(u.name, u.tags, this.colors[u.side], true, table);
      this.unitLayer.addChild(s.body);
      this.labelLayer.addChild(s.label);
      return s;
    });

    this.world.addChild(terrain, this.zones, this.fogSprite, this.doubt, this.orders, this.fire, this.unitLayer, this.clashes.effects, this.markers, this.labelLayer);
    this.flagNumbers = info.leaders.map((_, i) => {
      const text = new Text({
        text: String(i + 1),
        style: { fill: 0xffffff, fontSize: 12, fontFamily: "system-ui", fontWeight: "bold" },
        resolution: 2,
      });
      text.anchor.set(0.5);
      return text;
    });
    app.stage.addChild(this.world, this.flags, ...this.flagNumbers, this.screen);
  }

  static async create(
    el: HTMLElement,
    info: BattleInfo,
    viewer: number,
    unitFields: string[],
    contactFields: string[],
    courierFields: string[],
    table?: Table,
  ) {
    const app = new Application();
    await app.init({
      resizeTo: el,
      background: "#23262b",
      backgroundAlpha: table ? 0 : 1,
      antialias: true,
      autoDensity: true,
      resolution: Math.min(window.devicePixelRatio || 1, 2),
    });
    el.appendChild(app.canvas);
    const view = new BattleView(app, info, viewer, unitFields, contactFields, courierFields, table);
    app.renderer.on("resize", () => view.fit());
    view.fit();
    return view;
  }

  fit() {
    const { width, height } = this.app.screen;
    const m = this.info.map;
    const padding = this.table ? (width < 650 ? 0.9 : 0.79) : 0.95;
    this.zoom = Math.min(width / m.width, height / m.height) * padding;
    this.tx = (width - m.width * this.zoom) / 2;
    this.ty = (height - m.height * this.zoom) / 2;
  }

  toWorld(sx: number, sy: number) {
    return { x: (sx - this.tx) / this.zoom, y: (sy - this.ty) / this.zoom };
  }

  zoomAt(sx: number, sy: number, factor: number) {
    const before = this.toWorld(sx, sy);
    const m = this.info.map;
    const minZoom = Math.min(this.app.screen.width / m.width, this.app.screen.height / m.height) * 0.5;
    this.zoom = Math.min(Math.max(this.zoom * factor, minZoom), 6);
    this.tx = sx - before.x * this.zoom;
    this.ty = sy - before.y * this.zoom;
  }

  pan(dx: number, dy: number) {
    this.tx += dx;
    this.ty += dy;
  }

  setFog(visible: Uint8Array | null) {
    this.fogCanvas.update(visible);
    this.fogTexture.source.update();
  }

  /** Width in metres: the formation's, narrowing as the unit loses men. */
  unitWidth(i: number, men: number, form: number): number {
    const u = this.info.units[i];
    const f = this.info.formations[form]?.frontage ?? 1;
    return u.frontage * f * Math.max(0.35, Math.min(1, men / u.start_men));
  }

  unitDepth(i: number, form: number): number {
    return this.info.units[i].depth * (this.info.formations[form]?.depth ?? 1);
  }

  /** A contact's width and depth in metres, by its judged type and strength. */
  contactSize(c: ContactTable, id: number): { w: number; d: number } {
    const t = this.info.types[c.get(id, "type")];
    const f = this.info.formations[c.get(id, "form")];
    const men = (c.get(id, "lo") + c.get(id, "hi")) / 2;
    return {
      w: (t?.frontage ?? 100) * (f?.frontage ?? 1) * Math.max(0.35, Math.min(1, men / (t?.men ?? men))),
      d: (t?.depth ?? 20) * (f?.depth ?? 1),
    };
  }

  /** Your block under a world point. */
  unitAt(t: UnitTable, wx: number, wy: number, slop = 6 / this.zoom): number | null {
    let best: number | null = null;
    let bestD = Infinity;
    for (let i = 0; i < this.info.units.length; i++) {
      if (t.get(i, "gone") > 0) continue;
      const w = this.unitWidth(i, t.get(i, "men"), t.get(i, "form")) / 2 + slop;
      const d = this.unitDepth(i, t.get(i, "form")) / 2 + slop;
      const dist = this.table ? this.sprites[i].pick(wx, wy, slop) : hit(wx, wy, t.get(i, "x"), t.get(i, "y"), t.get(i, "fx"), t.get(i, "fy"), w, d);
      if (dist < bestD) {
        bestD = dist;
        best = i;
      }
    }
    return best;
  }

  /** The enemy contact under a world point. */
  contactAt(c: ContactTable, wx: number, wy: number, slop = 6 / this.zoom): number | null {
    let best: number | null = null;
    let bestD = Infinity;
    for (const id of c.ids()) {
      const { w, d } = this.contactSize(c, id);
      const dist = this.table ? this.contactSprites.get(id)?.sprite.pick(wx, wy, slop) ?? Infinity : hit(wx, wy, c.get(id, "x"), c.get(id, "y"), c.get(id, "fx"), c.get(id, "fy"), w / 2 + slop, d / 2 + slop);
      if (dist < bestD) {
        bestD = dist;
        best = id;
      }
    }
    return best;
  }

  /** Pennants are screen sized, including their click targets. */
  commanderAt(x: number, y: number) {
    return this.flagNumbers.findIndex((t) => t.visible && Math.abs(x - t.x) <= 16 && Math.abs(y - t.y) <= 13);
  }

  private drawCommanders(commands: CommandMap) {
    const { reports, selected, objective, watch, radius } = commands;
    const g = this.flags.clear();
    const color = this.colors[this.viewer];
    this.flagNumbers.forEach((text, i) => {
      const r = reports[i];
      text.visible = Number.isFinite(r?.x) && Number.isFinite(r?.y);
      if (!text.visible) return;
      const x = r.x * this.zoom + this.tx;
      const y = r.y * this.zoom + this.ty;
      const active = selected === i;
      const alpha = r.by < 0 ? 1 : Math.max(0.5, 1 - r.age / 600);
      const border = active ? 0xffdc82 : 0xfff9e6;
      g.circle(x, y, 4).fill(0x201810).stroke({ width: 1.5, color: border });
      g.moveTo(x, y).lineTo(x, y - 35).stroke({ width: 3, color: 0x291b13 });
      g.poly([x, y-34, x+32, y-34, x+27, y-24, x+32, y-14, x, y-14])
        .fill({ color, alpha }).stroke({ width: active ? 3 : 1.5, color: border, alpha });
      text.position.set(x + 13, y - 24);
      text.alpha = alpha;
      if (!active) return;
      g.circle(x, y, 9).stroke({ width: 2, color: border });
      const target = watch ?? objective;
      if (radius > 0 && target) {
        g.circle(target.x * this.zoom + this.tx, target.y * this.zoom + this.ty, radius * this.zoom)
          .fill({ color: 0x992211, alpha: 0.1 }).stroke({ color: 0x8c221b, width: 2 });
      }
      const dest = objective ?? (r.task >= 0 ? { x: r.ax, y: r.ay } : null);
      if (!dest) return;
      const dx = dest.x * this.zoom + this.tx;
      const dy = dest.y * this.zoom + this.ty;
      dashLine(g, x, y, dx, dy, 7, 5);
      g.stroke({ color: 0x201810, width: 2 });
      g.circle(dx, dy, 9).fill(color).stroke({ color: 0xffffff, width: 2 });
      g.circle(dx, dy, 3).fill(0xffffff);
    });
  }

  draw(s: DrawState) {
    this.drawCommanders(s.commands);
    this.world.position.set(this.tx, this.ty);
    this.world.scale.set(this.zoom);
    const px = 1 / this.zoom; // one screen pixel in metres
    const blend = this.table ? this.clashes.frame(!s.paused && !s.deploying && !s.ended) : 1;
    // The simulation measures melee centre to centre. Give the pieces room
    // to pivot and recoil in a crowd while preserving their map positions.
    const scale = this.table && !s.deploying ? 0.64 : 1;
    const { prev, curr, alpha } = s;
    const lerp = (i: number, f: UnitField) => prev.get(i, f) + (curr.get(i, f) - prev.get(i, f)) * alpha;
    const pos = (i: number) => {
      const drag = s.dragging.get(i);
      return drag ?? { x: lerp(i, "x"), y: lerp(i, "y") };
    };

    // Deployment zones.
    const z = this.zones.clear();
    if (this.table) this.fogSprite.visible = !s.deploying;
    if (s.deploying) {
      for (const side of this.info.sides) {
        const r = side.deploy_zone;
        const c = this.colors[side.id];
        const own = side.id === this.viewer;
        if (this.table) {
          if (!own) continue;
          z.rect(r.min.x, r.min.y, r.max.x - r.min.x, r.max.y - r.min.y).fill({ color: c, alpha: 0.055 });
          const { min, max } = r;
          dashLine(z, min.x, min.y, max.x, min.y, 16, 9);
          dashLine(z, max.x, min.y, max.x, max.y, 16, 9);
          dashLine(z, max.x, max.y, min.x, max.y, 16, 9);
          dashLine(z, min.x, max.y, min.x, min.y, 16, 9);
          z.stroke({ color: c, width: 1.3 * px, alpha: 0.75 });
          continue;
        }
        z.rect(r.min.x, r.min.y, r.max.x - r.min.x, r.max.y - r.min.y)
          .fill({ color: c, alpha: own ? 0.1 : 0.05 })
          .stroke({ width: (own ? 2 : 1) * px, color: c, alpha: own ? 0.8 : 0.4 });
      }
    }

    // Your blocks.
    const n = this.info.units.length;
    for (let i = 0; i < n; i++) {
      const sp = this.sprites[i];
      const show = curr.get(i, "gone") === 0;
      sp.body.visible = show;
      sp.label.visible = show && (!this.table || s.hover === i || (s.selected.has(i) && s.selected.size === 1));
      if (!show) continue;
      const p = pos(i);
      const fx = lerp(i, "fx");
      const fy = lerp(i, "fy");
      const state = curr.get(i, "state");
      const form = curr.get(i, "form");
      sp.draw(
        this.unitWidth(i, curr.get(i, "men"), form),
        this.unitDepth(i, form),
        state,
        s.selected.has(i) || (!!this.table && s.hover === i) || s.commands.selected === curr.get(i, "cmd"),
        curr.get(i, "melee") >= 0,
        curr.get(i, "morale"),
      );
      const lift = this.table && s.dragging.has(i) ? 1.12 : this.table && s.hover === i ? 1.05 : 1;
      sp.place(p.x, p.y, Math.atan2(fy, fx) + Math.PI / 2, scale * lift, blend);
      // As last reported: the older the news, the fainter the block.
      const stale = curr.get(i, "by") >= 0 ? Math.max(0.45, 1 - curr.get(i, "age") / 600) : 1;
      if (state === ROUTING) sp.body.alpha = stale * (0.55 + 0.45 * Math.abs(Math.sin(this.clashes.pulse(this.table !== undefined))));
      else sp.body.alpha = stale;
      sp.label.position.set(p.x, p.y + this.unitDepth(i, form) / 2 + 5 * px);
      sp.label.scale.set(px);
    }

    // Enemy contacts: where they were judged to be. Out of sight they fade, and a
    // ring shows how far they may have gone since.
    const c = s.contacts;
    const cpos = (id: number) => {
      const x = c.get(id, "x");
      const y = c.get(id, "y");
      if (!s.prevContacts.has(id)) return { x, y };
      return { x: s.prevContacts.get(id, "x") + (x - s.prevContacts.get(id, "x")) * alpha, y: s.prevContacts.get(id, "y") + (y - s.prevContacts.get(id, "y")) * alpha };
    };
    const doubt = this.doubt.clear();
    for (const [id, cs] of this.contactSprites) {
      if (c.has(id)) continue;
      cs.sprite.body.destroy({ children: true });
      cs.sprite.label.destroy();
      this.contactSprites.delete(id);
    }
    for (const id of c.ids()) {
      const type = c.get(id, "type");
      const sure = c.get(id, "conf") >= 0.8;
      let cs = this.contactSprites.get(id);
      if (!cs || cs.type !== type || cs.conf !== sure) {
        cs?.sprite.body.destroy({ children: true });
        cs?.sprite.label.destroy();
        const t = this.info.types[type];
        const sprite = new UnitSprite(guessedType(this.info, type, c.get(id, "conf")), t?.tags ?? [], this.colors[c.get(id, "side")], false, this.table);
        this.unitLayer.addChild(sprite.body);
        this.labelLayer.addChild(sprite.label);
        cs = { sprite, type, conf: sure };
        this.contactSprites.set(id, cs);
      }
      const sp = cs.sprite;
      const p = cpos(id);
      const { w, d } = this.contactSize(c, id);
      const state = c.get(id, "state");
      const inSight = c.get(id, "sight") > 0;
      const lost = c.get(id, "lost") > 0;
      sp.draw(w, d, state, s.inspectContact === id, false, -1);
      sp.place(p.x, p.y, Math.atan2(c.get(id, "fy"), c.get(id, "fx")) + Math.PI / 2, scale, blend);
      const age = c.get(id, "age");
      sp.body.alpha = inSight ? (state === ROUTING ? 0.55 + 0.45 * Math.abs(Math.sin(this.clashes.pulse(this.table !== undefined))) : 1) : lost ? 0.2 : Math.max(0.3, 0.7 - age / 1200);
      sp.label.visible = (!this.table && this.zoom > 0.15) || s.hoverContact === id || s.inspectContact === id;
      sp.label.alpha = inSight ? 1 : 0.6;
      sp.label.position.set(p.x, p.y + d / 2 + 4 * px);
      sp.label.scale.set(px);
      const err = c.get(id, "err");
      if (!inSight && err > w / 2) {
        doubt.circle(p.x, p.y, err).stroke({ width: 1 * px, color: this.colors[c.get(id, "side")], alpha: lost ? 0.15 : 0.35 });
      }
    }

    // The picture says "in melee", not which enemy. Only animate the
    // contact point if the viewer can actually see a nearby opponent.
    if (this.table && !s.deploying) {
      for (let i = 0; i < n; i++) {
        const body = this.sprites[i].body;
        let other: Container | undefined;
        let distance = 105;
        if (body.visible && curr.get(i, "melee") >= 0 && curr.get(i, "by") < 0) {
          for (const [id, contact] of this.contactSprites) {
            if (!c.get(id, "sight") || c.get(id, "lost")) continue;
            const target = contact.sprite.body;
            const d = Math.hypot(target.x - body.x, target.y - body.y);
            if (d < distance) {
              other = target;
              distance = d;
            }
          }
        }
        this.clashes.strike(i, body, other);
      }
    }

    // Orders for own units: faint for all, bold for selected.
    const o = this.orders.clear();
    for (let i = 0; i < n; i++) {
      if (curr.get(i, "gone") > 0) continue;
      const order = curr.get(i, "order");
      if (order <= 0) continue;
      const p = pos(i);
      const sel = s.selected.has(i);
      if (this.table && !sel && !s.deploying) continue;
      const ox = curr.get(i, "ox");
      const oy = curr.get(i, "oy");
      const color = order === 2 ? 0xb3322f : 0x1f2a44;
      o.moveTo(p.x, p.y).lineTo(ox, oy).stroke({ width: (sel ? 2 : 1) * px, color, alpha: sel ? 0.85 : 0.3 });
      if (order === 1) o.circle(ox, oy, 5 * px).stroke({ width: 1.5 * px, color, alpha: sel ? 0.9 : 0.35 });
      if (order === 2) this.arrowHead(o, p.x, p.y, ox, oy, px, color, sel ? 0.9 : 0.35);
    }
    // Orders still riding with couriers (dashed), for selected units.
    for (const c of s.couriers) {
      if (c.leader >= 0) {
        if (c.leader === s.commands.selected && c.order === 3) {
          dashLine(o, c.x, c.y, c.ox, c.oy, 10 * px, 6 * px);
          o.stroke({ width: 2 * px, color: this.colors[this.viewer] });
        }
        continue;
      }
      if (!s.selected.has(c.unit)) continue;
      const p = pos(c.unit);
      dashLine(o, p.x, p.y, c.ox, c.oy, 10 * px, 6 * px);
      o.stroke({ width: 1.5 * px, color: c.order === 2 ? 0xb3322f : 0x1f2a44, alpha: 0.7 });
    }
    // Range ring for a single selected block.
    if (s.selected.size === 1) {
      const i = [...s.selected][0];
      const range = this.info.units[i].range;
      if (range > 0) {
        const p = pos(i);
        o.circle(p.x, p.y, range).stroke({ width: 1 * px, color: 0x1f2a44, alpha: 0.35 });
      }
    }

    // Fire: yours at contacts, and contacts in sight at yours.
    const f = this.fire.clear();
    const flicker = 0.35 + 0.5 * Math.random();
    const volley = (a: { x: number; y: number }, b: { x: number; y: number }, art: boolean, color: number) =>
      f.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ width: (art ? 2 : 1) * px, color: art ? 0xff9a1f : lighten(color, 0.35), alpha: flicker * (art ? 0.9 : 0.6) });
    for (let i = 0; i < n; i++) {
      const t = curr.get(i, "fire");
      if (t < 0 || curr.get(i, "gone") > 0 || !c.has(t)) continue;
      volley(pos(i), cpos(t), this.info.units[i].tags.includes("artillery"), this.colors[this.viewer]);
    }
    for (const id of c.ids()) {
      const t = c.get(id, "fire");
      if (t < 0 || curr.get(t, "gone") > 0) continue;
      volley(cpos(id), pos(t), this.info.types[c.get(id, "type")]?.tags.includes("artillery") ?? false, this.colors[c.get(id, "side")]);
    }

    // Couriers and generals.
    const mk = this.markers.clear();
    const own = this.colors[this.viewer];
    for (const c of s.couriers) {
      mk.circle(c.x, c.y, 4 * px).fill(own).stroke({ width: 1.5 * px, color: 0xffffff });
    }
    for (let k = 0; k * 3 < s.generals.length; k++) {
      if (s.generals[k * 3 + 2] === 0) continue;
      const gx = s.generals[k * 3];
      const gy = s.generals[k * 3 + 1];
      const c = this.colors[k];
      const r = 7 * px;
      if (k === this.viewer && s.generalSelected) mk.circle(gx, gy, r * 2).stroke({ width: 2 * px, color: 0xffffff });
      mk.circle(gx, gy, r).fill(c).stroke({ width: 2 * px, color: 0xffffff });
      mk.moveTo(gx, gy - r).lineTo(gx, gy - r * 3.2).stroke({ width: 1.5 * px, color: 0x15171b });
      mk.poly([gx, gy - r * 3.2, gx + r * 1.8, gy - r * 2.7, gx, gy - r * 2.2]).fill(c);
    }
    for (const [i, p] of s.dragging) {
      const r = this.info.units[i];
      mk.circle(p.x, p.y, Math.max(r.frontage, r.depth) / 2 + 8 * px).stroke({ width: 1 * px, color: 0xffffff, alpha: 0.7 });
    }

    // Selection box (screen space).
    const sc = this.screen.clear();
    if (s.box) {
      const { x0, y0, x1, y1 } = s.box;
      sc.rect(Math.min(x0, x1), Math.min(y0, y1), Math.abs(x1 - x0), Math.abs(y1 - y0))
        .fill({ color: 0xffffff, alpha: 0.08 })
        .stroke({ width: 1, color: 0xffffff, alpha: 0.8 });
    }
  }

  private arrowHead(g: Graphics, x0: number, y0: number, x1: number, y1: number, px: number, color: number, alpha: number) {
    const len = Math.hypot(x1 - x0, y1 - y0);
    if (len < 1) return;
    const ux = (x1 - x0) / len;
    const uy = (y1 - y0) / len;
    const s = 10 * px;
    g.poly([x1, y1, x1 - ux * s - uy * s * 0.6, y1 - uy * s + ux * s * 0.6, x1 - ux * s + uy * s * 0.6, y1 - uy * s - ux * s * 0.6]).fill({ color, alpha });
  }
}

/** Squared distance from a world point to a block's centre if the point lies on
 * it (`w` and `d` are its half width and depth), else Infinity. */
function hit(wx: number, wy: number, x: number, y: number, fx: number, fy: number, w: number, d: number): number {
  // Local frame: front is -y. Right vector = (-fy, fx).
  const dx = wx - x;
  const dy = wy - y;
  const along = dx * -fy + dy * fx;
  const back = -(dx * fx + dy * fy);
  return Math.abs(along) <= w && Math.abs(back) <= d ? dx * dx + dy * dy : Infinity;
}
