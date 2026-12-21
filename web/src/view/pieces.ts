import { type Container, Graphics, Sprite, Texture } from "pixi.js";
import type { TableArt } from "../battles";

// Paint each die once. Wide shadow gutters sit outside the footprint used for
// picking. One shared relief texture per paint colour and emblem.
const dies = new Map<string, Texture>();
function cast(color: number, path: string): Texture {
  const key = color + path;
  const cached = dies.get(key);
  if (cached) return cached;
  const canvas = document.createElement("canvas");
  canvas.width = 640;
  canvas.height = 320;
  const ctx = canvas.getContext("2d")!;
  ctx.scale(2, 2);
  ctx.translate(160, 80);
  const gradient = (colors: string[], x = 0) => {
    const g = ctx.createLinearGradient(-x, -38, x, 38);
    colors.forEach((c, i) => g.addColorStop(i / (colors.length - 1), c));
    return g;
  };
  const face = (inset: number, offset: number, fill: string | CanvasGradient) => {
    ctx.beginPath();
    ctx.roundRect(-120 + inset, -38 + inset + offset, 240 - inset * 2, 76 - inset * 2, 6);
    ctx.fillStyle = fill;
    ctx.fill();
  };
  ctx.save();
  ctx.shadowColor = "#210b00f0";
  ctx.shadowBlur = 19;
  ctx.shadowOffsetX = 7;
  ctx.shadowOffsetY = 14;
  face(0, 9, "#1e0e06");
  ctx.restore();
  const brass = gradient(["#774015", "#ffdc89", "#9e591c", "#fff3ad", "#ae6727"], 95);
  face(0, 7, gradient(["#1e0802", "#663010", "#200b04", "#76431d", "#250f04"], 110));
  face(0, 0, "#301400");
  face(2, 0, brass);
  face(5, 0, "#210d05");
  face(7, 0, "#" + color.toString(16).padStart(6, "0"));
  face(7, 0, gradient(["#fff8", "#fff1", "#0001", "#0006", "#000a"]));
  for (const sign of [-1, 1]) {
    ctx.save();
    ctx.scale(sign, 1);
    ctx.fillStyle = brass;
    ctx.fillRect(39, -1, 56, 2);
    for (const x of [46, 53, 60]) {
      ctx.beginPath();
      ctx.moveTo(x, -11);
      ctx.lineTo(x + 8, 0);
      ctx.lineTo(x, 11);
      ctx.lineTo(x + 4, 0);
      ctx.fill();
    }
    for (const y of [-19, 19]) {
      ctx.beginPath();
      ctx.arc(101, y, 4, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = "#ffdf96";
    }
    ctx.restore();
  }
  // Always point the bright end of the block towards its front.
  ctx.fillStyle = "#ffedac";
  ctx.fillRect(-78, -36, 156, 4);
  ctx.fill(new Path2D("M-14 -38L0 -48L14 -38Z"));
  ctx.strokeStyle = brass;
  ctx.lineWidth = 3;
  ctx.beginPath();
  ctx.arc(0, 0, 29, 0, Math.PI * 2);
  ctx.fillStyle = "#14090366";
  ctx.fill();
  ctx.stroke();
  const emblem = new Path2D(path);
  ctx.shadowColor = "#160a00";
  ctx.shadowBlur = 4;
  ctx.shadowOffsetY = 3;
  ctx.fillStyle = gradient(["#ae6925", "#fff7c7", "#ffe8a1", "#bd7434"]);
  ctx.fill(emblem, "evenodd");
  const texture = Texture.from(canvas);
  dies.set(key, texture);
  return texture;
}

export function piece(art: TableArt, tags: string[], color: number) {
  const path = Object.entries(art.emblems).find(([tag]) => tags.includes(tag))?.[1];
  const sprite = new Sprite(cast(color, path ?? "M0 -15L15 0L0 15L-15 0Z"));
  sprite.anchor.set(0.5);
  return sprite;
}

type Clash = { start: number; period: number; target: Container };

/** Local visual clock. An impact is anchored at the observed front edge;
 * no hidden target lookup, damage roll or command is needed. */
export class Clashes {
  readonly effects = new Graphics();
  private engagements = new Map<number, Clash>();
  private time = 0;
  private last = performance.now();
  private reduce = matchMedia("(prefers-reduced-motion: reduce)");

  frame(running: boolean) {
    const now = performance.now();
    const dt = Math.min(80, now - this.last);
    if (running) this.time += dt;
    this.last = now;
    this.effects.clear();
    return this.reduce.matches || !running ? 1 : 1 - Math.exp(-dt / 95);
  }

  pulse(table: boolean) {
    return this.reduce.matches ? 1 : (table ? this.time : performance.now()) / 180;
  }

  strike(i: number, body: Container, target?: Container) {
    if (!target || this.reduce.matches) {
      this.engagements.delete(i);
      return;
    }
    let clash = this.engagements.get(i);
    if (!clash || this.time - clash.start >= clash.period) {
      clash = { start: this.time, period: 1050 + ((i * 293) % 780), target };
      this.engagements.set(i, clash);
    }
    if (clash.target !== target) return;
    const angle = Math.atan2(target.y - body.y, target.x - body.x);
    const cx = (body.x + target.x) / 2;
    const cy = (body.y + target.y) / 2;
    const t = (this.time - clash.start) / 1000;
    if (t > 0.85) return;
    // Wind up, drive forward, rebound and settle on a damped spring.
    const u = t - 0.16;
    const push = u < 0 ? -10 * Math.sin(t * 20) + 16 * (t / 0.16) ** 5
      : 16 * Math.exp(-7 * u) * Math.cos(24 * u);
    const recoil = u < 0 ? 0 : 17 * Math.exp(-8 * u) * Math.sin(22 * u);
    body.x += Math.cos(angle) * push;
    body.y += Math.sin(angle) * push;
    target.x += Math.cos(angle) * recoil;
    target.y += Math.sin(angle) * recoil;
    target.rotation -= recoil * 0.009;
    body.rotation += Math.sin(t * 26) * Math.exp(-5 * t) * 0.06;
    if (u < 0) return;
    const g = this.effects;
    const fade = Math.max(0, 1 - u / 0.68);
    for (let j = 0; j < 12; j++) {
      const a = angle + j * 2.4 + i + clash.start * 0.012;
      const r = (18 + (j * 31) % 60) * (1 - Math.exp(-5 * u));
      const x = cx + Math.cos(a) * r;
      const y = cy + Math.sin(a) * r * 0.6;
      g.circle(x, y, 6 + u * 31).fill({ color: j % 2 ? 0xf2ca85 : 0xb5783e, alpha: fade * 0.52 });
      if (u < 0.28) {
        const lift = 200 * u * (1 - u / 0.28);
        g.moveTo(x, y - lift).lineTo(x + Math.cos(a) * 12, y + Math.sin(a) * 12 - lift)
          .stroke({ width: 4, color: 0xffedac, alpha: 1 - u / 0.28 });
      }
    }
    if (u < 0.16) {
      const flash = 1 - u / 0.16;
      g.circle(cx, cy, 34 * flash).fill({ color: 0xffb839, alpha: 0.44 * flash });
      g.circle(cx, cy, 18 * flash).fill({ color: 0xfff6cb, alpha: flash });
    }
  }
}
