import { Container, Graphics, Sprite, Texture } from "pixi.js";
import type { Table } from "./table";
import type { Vec2 } from "../generated/Vec2";
import type { Camp } from "./camp";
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

export class WarPiece extends Container {
  readonly radius: number;
  readonly rise: number;
  private readonly shadow: Sprite;
  private readonly model = new Container();
  private readonly figure?: ReturnType<typeof miniature>;
  private readonly compass: Sprite;
  private readonly ring = new Graphics();
  private readonly frontageMarks = new Graphics();

  constructor(table: Table, typeKey: string, tags: string[], color: number, side: number) {
    super();
    const { art } = table;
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
    this.model.addChild(base);
    if (this.figure) {
      const { sprite, direction } = this.figure;
      sprite.scale.set(direction / 3, 1 / 3);
      this.model.addChild(sprite);
    } else {
      const path = Object.entries(art.emblems).find(([tag]) => tags.includes(tag))?.[1] ?? "M0 -17L17 0L0 17L-17 0Z";
      const coin = stamp(paint + path, 112, 112, ctx => medallion(ctx, path, paint));
      coin.scale.set(1 / 3);
      coin.y = FOOT_Y - 40;
      this.model.addChild(coin);
    }
    // An inset compass needle shows the formation heading even when the
    // sculpture would occlude a marker behind the base.
    this.compass = stamp("heading" + paint, 48, 48, ctx => {
      for (const [radius, fill] of [[23, "#2c1208"], [21, "#ffdf92"], [18, paint]] as const) {
        ctx.beginPath();
        ctx.arc(0, 0, radius, 0, Math.PI * 2);
        ctx.fillStyle = fill;
        ctx.fill();
      }
      ctx.fillStyle = "#fff6d8";
      ctx.fill(new Path2D("M0 -16L13 11L0 5L-13 11Z"));
    });
    this.compass.scale.set(1 / 3);
    this.compass.y = r * .29 + 7;
    this.model.addChild(this.compass);
    this.addChild(this.shadow, this.ring, this.frontageMarks, this.model);
  }

  highlight(frontage: number, selected: boolean, alert?: number) {
    const g = this.ring.clear();
    const marks = this.frontageMarks.clear();
    const r = this.radius;
    this.compass.visible = selected;
    if (selected) {
      g.ellipse(0, 16, r + 10, r * .34 + 12).stroke({ width: 10, color: 0x341603, alpha: .55 });
      g.ellipse(0, 16, r + 10, r * .34 + 12).stroke({ width: 6, color: 0xfff4ce });
      for (const x of [-frontage / 2, frontage / 2]) {
        marks.circle(x, 0, 7).fill(0x462311);
        marks.circle(x, 0, 4).fill(0xffe39d);
      }
    }
    if (alert) g.ellipse(0, 17, r + 4, r * .31 + 6).stroke({ width: 6, color: alert });
  }

  pick(dx: number, dy: number, slop: number) {
    // Invert the rigid body's lift and lean to pick its visible silhouette.
    const { x, y } = this.model.localTransform.applyInverse({ x: dx - this.x, y: dy - this.y });
    const r = this.radius;
    if ((x / (r + slop)) ** 2 + ((y - 5) / (r * .29 + 16 + slop)) ** 2 <= 1)
      return x * x + y * y;
    if (!this.figure) return Math.hypot(x, y + 40 - FOOT_Y) <= 40 ? 0 : Infinity;
    const { direction, height, width, mask } = this.figure;
    const u = Math.floor((.5 + direction * x / width) * MASK_SIZE);
    const v = Math.floor((y + this.rise) / height * MASK_SIZE);
    return u >= 0 && u < MASK_SIZE && v >= 0 && v < MASK_SIZE && mask[(v * MASK_SIZE + u) * 4 + 3] > 40 ? 0 : Infinity;
  }

  orient(angle: number, at: Vec2, light?: Camp["light"]) {
    this.frontageMarks.rotation = angle;
    this.compass.rotation = angle;
    let x = 5, y = 18;
    if (light?.intensity) {
      const dx = at.x - light.x, dy = at.y - light.y;
      const d = Math.hypot(dx, dy);
      const amount = 16 * light.intensity * Math.max(0, 1 - d / 740) / Math.max(d, 60);
      x += dx * amount;
      y += dy * amount;
    }
    this.shadow.position.set(x, y);
    this.position.set(0, 0);
    this.rock(0, 0);
  }

  rock(tilt: number, lift: number) {
    this.model.rotation = tilt;
    this.model.y = -lift;
    this.shadow.alpha = 1 - Math.min(.6, lift / 44);
  }
}

type Combatant = { body: Container; token?: WarPiece };
type Clash = { start: number; period: number; target: Combatant; counter: boolean; joined: number };

/** Choreography runs on the local presentation clock. Only the visible
 * pair moves, with no change to either reported position or combat state. */
export class Clashes {
  readonly effects = new Container();
  private readonly sparks = this.effects.addChild(new Graphics());
  private readonly flashes: Sprite[] = [];
  private readonly engagements = new Map<number, Clash>();
  private readonly reacting = new Set<Combatant>();
  private used = 0;
  private time = 0;
  private last = performance.now();
  private readonly reduce = matchMedia("(prefers-reduced-motion: reduce)");

  frame(running: boolean) {
    const now = performance.now();
    const dt = Math.min(80, now - this.last);
    if (running) this.time += dt;
    this.last = now;
    this.sparks.clear();
    this.reacting.clear();
    for (let i = 0; i < this.used; i++) this.flashes[i].visible = false;
    this.used = 0;
    return this.reduce.matches || !running ? 1 : 1 - Math.exp(-dt / 95);
  }

  pulse(table: boolean) {
    return this.reduce.matches ? 1 : (table ? this.time : performance.now()) / 180;
  }

  strike(i: number, unit: Combatant, target?: Combatant) {
    if (!target || this.reduce.matches || this.reacting.has(target)) {
      this.engagements.delete(i);
      return;
    }
    // A piece in a scrum can only be knocked back by one opponent at a time.
    this.reacting.add(target);
    let clash = this.engagements.get(i);
    if (!clash || clash.target !== target || this.time - clash.start >= clash.period) {
      const previous = clash?.target === target ? clash : undefined;
      clash = {
        start: this.time, period: 1270 + (i * 293) % 580, target,
        counter: previous ? !previous.counter : false, joined: previous?.joined ?? this.time,
      };
      this.engagements.set(i, clash);
    }
    const t = (this.time - clash.start) / 1000;
    const attacker = clash.counter ? target : unit;
    const defender = clash.counter ? unit : target;
    const a = attacker.token, b = defender.token;
    if (!a || !b) return;
    const from = attacker.body, to = defender.body;
    const dx = to.x - from.x, dy = to.y - from.y;
    const angle = Math.atan2(dy, dx);
    const nx = Math.cos(angle), ny = Math.sin(angle);
    // Closely packed formations can have overlapping bases. Give the pair
    // a small amount of room to trade blows about their shared midpoint.
    const distance = Math.hypot(dx, dy);
    const width = a.radius * from.scale.x + b.radius * to.scale.x;
    const height = (dy > 0 ? b.rise * to.scale.x : a.rise * from.scale.x) + 20;
    const space = Math.hypot(nx * width, ny * height);
    const part = Math.min(27, Math.max(0, (space + 7 - distance) * .5)) *
      Math.min(1, (this.time - clash.joined) / 180);
    a.position.set(-nx * part / from.scale.x, -ny * part / from.scale.x);
    b.position.set(nx * part / to.scale.x, ny * part / to.scale.x);
    if (t > 1.05) return;
    const travel = Math.max(11, Math.min(46, distance + part * 2 - width * Math.hypot(nx, ny * .52) + 5));
    const side = Math.abs(nx) > .28 ? Math.sign(nx) : (i % 2 ? 1 : -1);
    const u = t - .30;
    // Load up, spring off the table, then meet the other piece at the rim.
    if (u < 0) {
      const load = Math.sin(Math.min(1, t / .18) * Math.PI / 2) ** 2;
      const drive = Math.max(0, (t - .18) / .12);
      const push = -21 * load + (21 + travel) * drive * drive;
      a.position.set(nx * (push - part) / from.scale.x, ny * (push - part) / from.scale.x);
      a.rock(side * (-.15 * load + .34 * drive), 7 * load + 19 * Math.sin(Math.PI * drive));
      b.rock(-side * .045 * load, 0);
      return;
    }
    // Damped recoil. The heavier base resists the hit and settles sooner.
    const rebound = Math.exp(-7 * u) * Math.cos(22 * u);
    const shock = Math.exp(-6.5 * u) * Math.sin(19 * u);
    const mass = Math.min(1.35, a.radius / b.radius);
    const knock = part + (48 * shock + 14 * Math.sin(10 * u) * Math.exp(-5 * u)) * mass;
    const lunge = travel * rebound - part;
    a.position.set(nx * lunge / from.scale.x, ny * lunge / from.scale.x);
    b.position.set(nx * knock / to.scale.x, ny * knock / to.scale.x);
    a.rock(side * (.19 * rebound - .23 * shock), 7 * Math.abs(rebound));
    b.rock(side * (.52 * shock * mass - .045 * rebound), 25 * Math.abs(shock) * mass);
    const cx = (from.x + to.x + nx * travel) / 2;
    const cy = (from.y + to.y + ny * travel) / 2;
    this.impact(cx, cy, angle, u, i + clash.start * .012);
  }

  private impact(cx: number, cy: number, angle: number, u: number, seed: number) {
    const g = this.sparks;
    const y = cy - 14;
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
      flash.position.set(cx, y);
      flash.setSize(145 + 220 * u);
      flash.alpha = (1 - u / .23) ** 2;
    }
    const spread = 1 - Math.exp(-6 * u);
    if (u < .39) {
      const r = 14 + spread * 90;
      g.ellipse(cx, cy + 15, r, r * .45).stroke({ color: 0xffe2a3, width: 4, alpha: .8 * (1 - u / .39) ** 2 });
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
      const sy = y + vy * r * p * .6 - r * 2.2 * p * (1 - p);
      const tail = Math.min(.16, p) * r;
      const tx = x - vx * tail, ty = sy - (vy * .6 - 2.2 * (1 - 2 * p)) * tail;
      g.moveTo(tx, ty).lineTo(x, sy).stroke({ width: 6, color: 0xff7b12, alpha: .8 * (1 - p) });
      g.moveTo(tx, ty).lineTo(x, sy).stroke({ width: 3, color: 0xffffd9, alpha: 1 - p });
    }
  }
}
