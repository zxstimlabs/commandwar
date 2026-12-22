import { Container, Graphics, Sprite, Texture } from "pixi.js";
import type { Table } from "./table";
import type { Vec2 } from "../generated/Vec2";
import type { Camp } from "./camp";
import { footprint, distanceToMark } from "./footprint";
import { EDGES, FRONT, REAR, edgePath } from "./pressure";
import { hash } from "./terrain";

type Pen = CanvasRenderingContext2D;
const dies = new Map<string, Texture>();

// Share each timber, cast shadow and stamped bronze die across the army.
// Mipmaps keep the fine relief stable when the camera pulls back.
function stamp(key: string, w: number, h: number, draw: (ctx: Pen) => void) {
  if (!dies.has(key)) {
    const c = document.createElement("canvas");
    c.width = w * 3;
    c.height = h * 3;
    const ctx = c.getContext("2d")!;
    ctx.scale(3, 3);
    ctx.translate(w / 2, h / 2);
    draw(ctx);
    const texture = Texture.from(c);
    texture.source.autoGenerateMipmaps = true;
    dies.set(key, texture);
  }
  const sprite = new Sprite(dies.get(key)!);
  sprite.anchor.set(.5);
  return sprite;
}

function finish(ctx: Pen, colors: string[], tilt = 0) {
  const g = ctx.createLinearGradient(-tilt, -37, tilt, 37);
  colors.forEach((c, i) => g.addColorStop(i / (colors.length - 1), c));
  return g;
}

// A turned foot viewed from above. Each course overlaps the one beneath it.
// The horizontal reflections stay fixed as the formation changes direction.
function plinth(ctx: Pen, r: number, ivory: boolean, color: string) {
  const polish = (colors: string[]) => {
    const g = ctx.createLinearGradient(-r, 0, r, 0);
    colors.forEach((c, i) => g.addColorStop(i / (colors.length - 1), c));
    return g;
  };
  const metal = polish(["#351808", "#ad6422", "#fff6c0", "#eeb262", "#95531b", "#6b3212", "#f4be66", "#47210c"]);
  const stock = polish(ivory
    ? ["#7c4d2d", "#e5bd84", "#fff8dd", "#f9e6bf", "#c6975e", "#86502b"]
    : ["#1e0c05", "#79401e", "#aa6635", "#632f16", "#391708", "#1e0e07"]);
  const enamel = polish(["#000a", "#0001", "#fffb", "#fff1", "#0002", "#0007", "#fff3", "#000a"]);
  const oval = (y: number, inset: number, fill: string | CanvasGradient) => {
    ctx.beginPath();
    ctx.ellipse(0, y, r - inset, (r - inset) * .29, 0, 0, Math.PI * 2);
    ctx.fillStyle = fill;
    ctx.fill();
  };
  oval(20, 0, "#281306");
  oval(18, 0, metal);
  oval(15, 1, "#3f1e0a");
  oval(14, 2, color);
  oval(14, 2, enamel);
  oval(4, 2, "#311607");
  oval(3, 2, metal);
  oval(0, 3, "#552a0e");
  oval(-1, 6, stock);
  oval(-6, 8, "#31180b");
  oval(-7, 7, metal);
  oval(-10, 7, "#ffe2a0");
  oval(-11, 9, "#78451c");
  oval(-11, 11, stock);
  ctx.save();
  ctx.clip();
  for (let i = 0; i < 170; i++) {
    ctx.fillStyle = i % 2 ? "#ffc8752e" : "#16070530";
    ctx.fillRect((hash(i, 37) * 2 - 1) * r, hash(i, 53) * 40 - 31, 4, .6);
  }
  ctx.scale(1, .28);
  const contact = ctx.createRadialGradient(4, -35, 0, 4, -35, r * .88);
  contact.addColorStop(0, "#190905fa");
  contact.addColorStop(.65, "#230e04aa");
  contact.addColorStop(1, "#230e0400");
  ctx.fillStyle = contact;
  ctx.fillRect(-r, -150, r * 2, 220);
  ctx.restore();
}

// The rim, beading and raised emblem keep the same overhead light as the table.
function medallion(ctx: Pen, path: string, color: string) {
  const ring = (r: number, fill: string | CanvasGradient) => {
    ctx.fillStyle = fill;
    ctx.beginPath();
    ctx.arc(0, 0, r, 0, Math.PI * 2);
    ctx.fill();
  };
  const bronze = finish(ctx, ["#ffeda4", "#99521b", "#ffdb77", "#894318", "#592a0b"], 18);
  ctx.shadowColor = "#1c0904df";
  ctx.shadowBlur = 12;
  ctx.shadowOffsetY = 9;
  ring(40, "#351a0b");
  ctx.shadowColor = "transparent";
  ring(38, bronze);
  ring(35, "#623512");
  for (let i = 0; i < 36; i++) {
    ctx.rotate(Math.PI / 18);
    ctx.fillStyle = "#f5c973";
    ctx.beginPath();
    ctx.arc(33, 0, 1.6, 0, Math.PI * 2);
    ctx.fill();
  }
  ring(31, color);
  ring(31, finish(ctx, ["#100400aa", "#0d000050", "#0001"], 22));
  const symbol = new Path2D(path);
  ctx.scale(1.13, 1.13);
  ctx.translate(0, 2);
  ctx.fillStyle = "#210c04";
  ctx.lineWidth = 2;
  ctx.strokeStyle = "#2b1008";
  ctx.stroke(symbol);
  ctx.fill(symbol, "evenodd");
  ctx.translate(0, -3);
  ctx.strokeStyle = "#ffea99";
  ctx.lineWidth = .85;
  ctx.stroke(symbol);
  ctx.fillStyle = finish(ctx, ["#aa6124", "#ffe29b", "#fff5c4", "#d58a30", "#ffdf88"], 11);
  ctx.fill(symbol, "evenodd");
}

// Cache a small silhouette per sculpt. Picking skips gaps between legs,
// tusks and crests without reading pixels back from the renderer.
const masks = new WeakMap<Texture, Uint8ClampedArray>();
const MASK_SIZE = 64;
const FOOT_Y = -5;

// Share a mipmapped sculpture across units of the same type.
function miniature(table: Table, key: string, side: number) {
  const sheet = table.miniatures;
  const spec = table.art.miniatures?.troops[key];
  if (!sheet || !spec) return;
  const { rect: [x, y, w, h], height } = spec;
  if (!(height > 0 && w > 0 && h > 0) || x < 0 || y < 0 ||
      x + w > sheet.naturalWidth || y + h > sheet.naturalHeight) return;
  const width = height * w / h;
  const sprite = stamp(JSON.stringify([sheet.src, spec]), Math.ceil(width + 32), height + 60, ctx => {
    ctx.translate(0, height / 2);
    ctx.shadowColor = "#1a080275";
    ctx.shadowBlur = 10;
    ctx.shadowOffsetX = 5;
    ctx.shadowOffsetY = 7;
    ctx.drawImage(sheet, x, y, w, h, -width / 2, -height, width, height);
  });
  sprite.anchor.y = (height + 30 - FOOT_Y) / (height + 60);
  const direction = table.art.miniatures?.mirror_sides?.includes(side) ? -1 : 1;
  let mask = masks.get(sprite.texture);
  if (!mask) {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = MASK_SIZE;
    const ctx = canvas.getContext("2d")!;
    ctx.drawImage(sheet, x, y, w, h, 0, 0, MASK_SIZE, MASK_SIZE);
    mask = ctx.getImageData(0, 0, MASK_SIZE, MASK_SIZE).data;
    masks.set(sprite.texture, mask);
  }
  return { sprite, height, width, direction, mask };
}

/** A formation stays on the parchment. The miniature is a separate,
 * upright annotation which can be lifted away without changing its orders. */
export class WarPiece extends Container {
  private readonly mark = this.addChild(new Graphics());
  private readonly rim = this.addChild(new Graphics());
  private rimMask = -1;
  private readonly badge: Sprite;
  private readonly sculpture = new Container();
  private readonly markers: Table["art"]["markers"];
  private points: number[] = [];
  private halfWidth = 0;
  private halfDepth = 0;
  private badgeOffset = 0;
  private iconScale = 1;
  private readonly numeral?: Sprite;
  private readonly iconGap = 27;
  readonly radius: number;
  readonly rise: number;
  private readonly shadow: Sprite;
  private readonly figure?: ReturnType<typeof miniature>;
  constructor(table: Table, private readonly typeKey: string, tags: string[],
              private readonly color: number, side: number, name = "") {
    super();
    const { art } = table;
    this.markers = art.markers;
    const suffix = name.split(" ").pop()!;
    const path = Object.entries(art.emblems).find(([tag]) => tags.includes(tag))?.[1] ?? "M0 -17L17 0L0 17L-17 0Z";
    this.badge = this.addChild(stamp("badge" + path, 56, 56, ctx => {
      ctx.fillStyle = "#ffebba";
      ctx.fill(new Path2D(path), "evenodd");
    }));
    if (this.markers?.troops?.[typeKey] !== "wedge" && this.markers?.suffixes?.includes(suffix)) {
      this.numeral = this.addChild(stamp("numeral" + suffix, 56, 56, ctx => {
        ctx.fillStyle = "#ffebba";
        ctx.font = "bold 35px Georgia, serif";
        ctx.textAlign = "center";
        ctx.fillText(suffix, 0, 12, 47);
      }));
    }
    this.figure = miniature(table, typeKey, side);
    const paint = "#" + color.toString(16).padStart(6, "0");
    const ivory = art.materials?.[side] === "ivory";
    const r = this.radius = Math.max(54, Math.round((this.figure?.width ?? 0) * .54 + 4));
    this.rise = (this.figure?.height ?? 80) - FOOT_Y;
    this.shadow = stamp("round-shadow", 220, 120, ctx => {
      ctx.scale(1, .4);
      const fade = ctx.createRadialGradient(0, 0, 0, 0, 0, 108);
      fade.addColorStop(0, "#1b0803ed");
      fade.addColorStop(.55, "#1b0803af");
      fade.addColorStop(.8, "#2510064a");
      fade.addColorStop(1, "#2a0c0300");
      ctx.fillStyle = fade;
      ctx.fillRect(-110, -150, 220, 300);
    });
    this.shadow.setSize(r * 3.14, r * 1.49);
    const base = stamp("base" + paint + ivory + r, 2 * r + 4, r + 60, ctx => plinth(ctx, r, ivory, paint));
    base.scale.set(1 / 3, .85 / 3);
    this.sculpture.addChild(this.shadow, base);
    if (this.figure) {
      const { sprite, direction } = this.figure;
      sprite.scale.set(direction / 3, 1 / 3);
      this.sculpture.addChild(sprite);
    } else {
      const coin = stamp(paint + path, 112, 112, ctx => medallion(ctx, path, paint));
      coin.scale.set(1 / 3);
      coin.y = FOOT_Y - 40;
      this.sculpture.addChild(coin);
    }
    this.hideMiniature();
    this.addChild(this.sculpture);
  }

  get spanY() {
    return Math.abs(Math.sin(this.mark.rotation)) * this.halfWidth * this.mark.scale.x + Math.abs(Math.cos(this.mark.rotation)) * this.halfDepth * this.mark.scale.y;
  }

  draw(width: number, depth: number, form: string, selected: boolean, alert?: number, routing = false) {
    const shape = this.markers?.forms?.[form] ?? this.markers?.troops?.[this.typeKey] ?? "box";
    const w = this.halfWidth = width / 2, h = this.halfDepth = depth / 2;
    // A ragged rear and a trail of fragments distinguish a rout from an
    // orderly withdrawal. Only the remaining core is a pointer target.
    const { points, front } = routing ? {
      points: [-w,-h, w,-h, w,h*.75, w*.56,h*.45, w*.3,h, -.1*w,.64*h, -.5*w,h, -w,h*.6], front: 1,
    } : footprint(shape, w, h);
    this.points = points;
    this.rimMask = -1;
    const g = this.mark.clear();
    const dark = 0x170e0b, gold = 0xffdf96;
    if (selected) {
      g.poly(points).stroke({ color: 0x563715, width: 21, join: "round" });
      g.poly(points).stroke({ color: 0xfff4bf, width: 16, join: "round" });
    }
    g.poly(points).fill(this.color).stroke({ color: dark, alpha: .74, width: 5, join: "round" });
    g.poly(points).fill({color: dark, alpha: .16});
    const inset = points.map((v, i) => v * (1 - Math.min(.28, (i % 2 ? 5 / h : 6 / w))));
    g.poly(inset).stroke({ width: 2, color: gold, alpha: .7, join: "round" });
    g.poly(inset.slice(0, (front + 1) * 2), false)
      .stroke({ color: alert ?? gold, width: 6, join: "round", cap: "round" });
    const arrow = [-14, -h-9, 0, -h-21, 14, -h-9];
    g.poly(arrow, false).stroke({ color: dark, width: 9, join: "round", cap: "round" });
    g.poly(arrow, false).stroke({ color: 0xffefbb, width: 4, join: "round", cap: "round" });
    if (routing) {
      for (const x of [-.88, -.46, -.21, .42, .76]) {
        const y = h + 11 + Math.abs(Math.sin(x * 14)) * 17;
        g.poly([x*w, y-6, x*w+8, y-4, x*w+2, y+6, x*w-4, y+1]).fill(this.color).stroke({width: 1, color: dark});
      }
    } else if (shape === "box" && w >= (this.numeral ? 80 : 57)) {
      for (const sign of [-1, 1]) for (let i = 0; i < 3; i++)
        g.circle(sign * (w - 16 - i * 12), 0, 3).fill(gold);
    }
    this.badgeOffset = shape === "wedge" ? h * .19 : 0;
    const scale = Math.max(.1, Math.min(1.26, (depth - 12) / (shape === "wedge" ? 61 : 55),
      (width - 10) / (this.numeral ? 110 : 58)));
    this.iconScale = scale;
  }

  /** Draw all threatened sides together. The brighter inner stroke stays
   * legible against either army, even with the pulsing disabled. */
  pressure(mask: number, pulse: number) {
    const g = this.rim;
    g.visible = mask !== 0;
    if (!mask) return;
    g.alpha = .88 + .12 * Math.sin(pulse);
    g.rotation = this.mark.rotation;
    g.scale.copyFrom(this.mark.scale);
    if (mask === this.rimMask) return;
    this.rimMask = mask;
    g.clear();
    for (const edge of EDGES) {
      if (!(mask & edge)) continue;
      const { path, nx, ny } = edgePath(this.points, edge, this.halfWidth, this.halfDepth);
      if (path.length < 4) continue;
      const color = edge === FRONT ? 0xff9b20 : 0xff3225;
      for (const [width, ink] of [[15, 0x53180a], [11, color], [3, 0xffedb8]]) {
        g.poly(path, false).stroke({ color: ink, width, cap: "round", join: "round" });
      }
      if (edge === FRONT) continue;
      // Inward points distinguish flanks and rear without relying on colour.
      // Seat both rear marks on the contour, clear of the unit emblem.
      for (const fraction of edge === REAR ? [.25, .75] : [.5]) {
        const i = Math.round((path.length / 2 - 1) * fraction) * 2;
        const x = path[i], y = path[i + 1];
        const point = [x - nx*8, y - ny*8, x + nx*10 - ny*10, y + ny*10 + nx*10,
          x + nx*10 + ny*10, y + ny*10 - nx*10];
        g.poly(point).fill(0xfff1c0).stroke({ width: 3, color: 0x911a0b, join: "round" });
      }
    }
  }

  /** Clear both the figure and its hit area on the first battle frame,
   * even if the player starts while hovering or zoomed in. */
  hideMiniature() {
    this.sculpture.visible = false;
    this.sculpture.alpha = 0;
  }

  /** Prefer the right edge. If another emblem is there, use the left.
   * Automatic pieces yield to crowded lines. A player's focus always wins. */
  reveal(focus: boolean, auto: boolean, neighbours: Combatant[], blend: number) {
    const layer = this.sculpture;
    const size = focus ? .94 : .56;
    let show = focus || auto;
    if (show) {
      const angle = this.mark.rotation;
      const dx = Math.cos(angle), dy = Math.sin(angle);
      const clearance = this.numeral ? 52 * this.badge.scale.x * 3 : 34;
      const reach = Math.max(this.halfWidth * this.mark.scale.x, this.radius * size + clearance);
      const at = this.parent!;
      const room = (sign: number) => {
        let nearest = Infinity;
        for (const other of neighbours) {
          if (other.body === at) continue;
          const x = other.body.x - at.x - dx * reach * sign;
          const y = other.body.y - at.y - dy * reach * sign;
          nearest = Math.min(nearest, x*x + y*y);
        }
        return nearest;
      };
      const preferred = dx < 0 ? -1 : 1;
      const right = room(preferred), left = room(-preferred);
      const limit = (this.radius * size + 62) ** 2;
      if (!focus && Math.max(left, right) < limit) show = false;
      if (show) {
        const offset = preferred * (right < limit && left > right ? -reach : reach);
        layer.x = dx * offset;
        layer.y = dy * offset + this.rise * size * .43 + 10;
      }
    }
    layer.alpha += (Number(show) - layer.alpha) * blend;
    layer.visible = layer.alpha > .015;
    if (layer.visible) {
      if (show) layer.scale.set(layer.scale.x + (size - layer.scale.x) * blend);
      layer.pivot.y = (layer.alpha - 1) * 32;
    }
  }

  pick(dx: number, dy: number, slop: number) {
    const point = { x: dx - this.x, y: dy - this.y };
    const local = this.mark.localTransform.applyInverse(point);
    const dist = distanceToMark(this.points, local.x, local.y);
    if (!dist) return 0;
    const near = dist < slop * slop ? dist : Infinity;
    if (!this.sculpture.visible || this.sculpture.alpha < .35) return near;
    const { x, y } = this.sculpture.localTransform.applyInverse(point);
    const r = this.radius;
    if ((x / r) ** 2 + ((y - 5) / (r * .29 + 16)) ** 2 <= 1) return 0;
    if (!this.figure) return Math.hypot(x, y + 40 - FOOT_Y) <= 40 ? 0 : near;
    const { direction, height, width, mask } = this.figure;
    const u = Math.floor((.5 + direction * x / width) * MASK_SIZE);
    const v = Math.floor((y + this.rise) / height * MASK_SIZE);
    return u >= 0 && u < MASK_SIZE && v >= 0 && v < MASK_SIZE && mask[(v * MASK_SIZE + u) * 4 + 3] > 40 ? 0 : near;
  }

  orient(angle: number, at: Vec2, light?: Camp["light"]) {
    this.mark.rotation = angle;
    this.compress(1, 1);
    this.position.set(0, 0);
    if (!this.sculpture.visible) return;
    let x = 5, y = 18;
    if (light?.intensity) {
      const dx = at.x - light.x, dy = at.y - light.y;
      const d = Math.hypot(dx, dy);
      const amount = 16 * light.intensity * Math.max(0, 1 - d / 740) / Math.max(d, 60);
      x += dx * amount;
      y += dy * amount;
    }
    this.shadow.position.set(x, y);
  }

  compress(sx: number, sy: number) {
    const angle = this.mark.rotation;
    this.mark.scale.set(sx, sy);
    if (this.rim.visible) this.rim.scale.set(sx, sy);
    const size = Math.min(this.iconScale, (this.halfWidth * 2 * sx - 6) / (this.numeral ? 110 : 58),
      (this.halfDepth * 2 * sy - 6) / 52);
    this.badge.scale.set(Math.max(.1, size) / 3);
    this.numeral?.scale.copyFrom(this.badge.scale);
    // The pair follows the long axis, while each glyph stays upright.
    const dx = Math.cos(angle), dy = Math.sin(angle);
    const gap = this.numeral ? this.iconGap * this.badge.scale.x * 3 * (dx < 0 ? -1 : 1) : 0;
    this.badge.position.set(-dx * gap - dy * this.badgeOffset * sy, -dy * gap + dx * this.badgeOffset * sy);
    this.numeral?.position.set(dx * gap, dy * gap);
  }

  /** Nearest point on the oriented marker bounds, in map coordinates. */
  nearest(center: Vec2, p: Vec2) {
    const c = Math.cos(this.mark.rotation), s = Math.sin(this.mark.rotation);
    const w = this.halfWidth * this.mark.scale.x, h = this.halfDepth * this.mark.scale.y;
    const dx = p.x - center.x, dy = p.y - center.y;
    const x = Math.max(-w, Math.min(w, dx * c + dy * s));
    const y = Math.max(-h, Math.min(h, dy * c - dx * s));
    return { x: center.x + x*c - y*s, y: center.y + x*s + y*c };
  }
}

type Combatant = { body: Container; token?: WarPiece };

/** Choreography runs on the local presentation clock. Only the visible
 * pair moves, with no change to either reported position or combat state. */
export class Clashes {
  readonly effects = new Container();
  private readonly sparks = this.effects.addChild(new Graphics());
  private readonly flashes: Sprite[] = [];
  private used = 0;
  private time = 0;
  private last = performance.now();
  private readonly reduce = matchMedia("(prefers-reduced-motion: reduce)");

  get elapsed() { return this.time; }

  frame(running: boolean, deploying: boolean, rate: number) {
    const now = performance.now();
    const dt = Math.min(80, now - this.last);
    // Let the fronts brace between blows at real time. Cap the effect rate
    // during fast-forward so the flashes stay distinct.
    if (running) this.time += dt * Math.min(1, rate * .6);
    this.last = now;
    this.sparks.clear();
    for (let i = 0; i < this.used; i++) this.flashes[i].visible = false;
    this.used = 0;
    return this.reduce.matches || (!running && !deploying) ? 1 : 1 - Math.exp(-dt / (deploying ? 52 : 95));
  }

  pulse(table: boolean) {
    return this.reduce.matches ? 1 : (table ? this.time : performance.now()) / 180;
  }

  /** One impulse per observed shock charge. Continuing melee only lights
   * the affected edges. A block pressed on several sides stays anchored. */
  strike(attacker: Combatant, defender: Combatant, t: number, seed: number, anchored: boolean) {
    if (this.reduce.matches) return;
    const a = attacker.token, b = defender.token;
    if (!a || !b) return;
    const from = attacker.body, to = defender.body;
    const dx = to.x - from.x, dy = to.y - from.y;
    const angle = Math.atan2(dy, dx);
    const nx = Math.cos(angle), ny = Math.sin(angle);
    // A short impulse keeps each flat front aligned to its reported location.
    const travel = Math.min(13, Math.hypot(dx, dy) * .17);
    if (t > 1.05) return;
    const u = t - .30;
    // Draw back briefly before the two fronts meet.
    if (u < 0) {
      const load = Math.sin(Math.min(1, t / .18) * Math.PI / 2) ** 2;
      const drive = Math.max(0, (t - .18) / .12);
      const push = -6 * load + (6 + travel) * drive * drive;
      a.position.set(nx * push / from.scale.x, ny * push / from.scale.x);
      return;
    }
    // A short, damped recoil keeps the two fronts legible.
    const rebound = Math.exp(-7 * u) * Math.cos(22 * u);
    const shock = Math.exp(-6.5 * u) * Math.sin(19 * u);
    const mass = Math.min(1.35, a.radius / b.radius);
    const knock = (13 * shock + 4 * Math.sin(10 * u) * Math.exp(-5 * u)) * mass;
    const lunge = travel * rebound;
    a.position.set(nx * lunge / from.scale.x, ny * lunge / from.scale.x);
    if (!anchored) b.position.set(nx * knock / to.scale.x, ny * knock / to.scale.x);
    // A flank strike can be far from the midpoint between two centres.
    // Project onto both edges to seat the flash at their meeting point.
    if (u > .75) return;
    let cx = (from.x + to.x) / 2, cy = (from.y + to.y) / 2;
    for (let pass = 0; pass < 4; pass++) {
      const p = a.nearest(from, { x: cx, y: cy });
      const q = b.nearest(to, { x: cx, y: cy });
      cx = (p.x + q.x) / 2;
      cy = (p.y + q.y) / 2;
    }
    this.impact(cx, cy, angle, u, seed);
  }

  private impact(cx: number, cy: number, angle: number, u: number, seed: number) {
    const g = this.sparks;
    if (u < .23) {
      let flash = this.flashes[this.used];
      if (!flash) {
        flash = stamp("impact", 160, 160, ctx => {
          const bloom = ctx.createRadialGradient(0, 0, 0, 0, 0, 80);
          bloom.addColorStop(0, "#ffffeb");
          bloom.addColorStop(.15, "#ffd37aff");
          bloom.addColorStop(.45, "#ff731960");
          bloom.addColorStop(1, "#ff460000");
          ctx.fillStyle = bloom;
          ctx.fillRect(-80, -80, 160, 160);
        });
        flash.blendMode = "add";
        this.flashes.push(this.effects.addChild(flash));
      }
      this.used++;
      flash.visible = true;
      flash.position.set(cx, cy);
      flash.setSize(145 + 220 * u);
      flash.alpha = (1 - u / .23) ** 2;
    }
    const spread = 1 - Math.exp(-6 * u);
    if (u < .39) {
      const r = 14 + spread * 90;
      g.ellipse(cx, cy, r, r * .45).stroke({ color: 0xffe2a3, width: 4, alpha: .8 * (1 - u / .39) ** 2 });
    }
    // A short line of light runs along the seam as the two fronts meet.
    if (u < .26) {
      const reach = 12 + spread * 66;
      const x = Math.sin(angle) * reach, y = Math.cos(angle) * reach;
      g.moveTo(cx - x, cy + y).lineTo(cx + x, cy - y)
        .stroke({ color: 0xffefb8, width: 7, alpha: (1 - u / .26) ** 2, cap: "round" });
    }
    for (let j = 0; j < 14; j++) {
      const a = angle + j * 2.4 + seed;
      const vx = Math.cos(a), vy = Math.sin(a);
      const r = 44 + (j * 31) % 58;
      if (j % 2 === 0) {
        g.circle(cx + vx * r * spread, cy + 12 + vy * r * .42 * spread, 5 + u * 29)
          .fill({ color: j % 4 ? 0xffdc97 : 0xb4793d, alpha: .37 * (1 - u / .75) });
      }
      // Individually timed brass sparks follow ballistic arcs away from contact.
      const life = .22 + (j * 17 % 25) * .01;
      if (u >= life) continue;
      const p = u / life;
      const x = cx + vx * r * p;
      const sy = cy + vy * r * p * .6 - r * 2.2 * p * (1 - p);
      const tail = Math.min(.16, p) * r;
      const tx = x - vx * tail, ty = sy - (vy * .6 - 2.2 * (1 - 2 * p)) * tail;
      g.moveTo(tx, ty).lineTo(x, sy).stroke({ width: 6, color: 0xff7b12, alpha: .8 * (1 - p) });
      g.moveTo(tx, ty).lineTo(x, sy).stroke({ width: 3, color: 0xffffd9, alpha: 1 - p });
    }
  }
}
