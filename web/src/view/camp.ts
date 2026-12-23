import { Container, Graphics, Sprite, Texture } from "pixi.js";
import type { Vec2 } from "../generated/Vec2";
import { Parchment } from "./parchment";
import { Ruler } from "./ruler";
import type { Table, TableSurface } from "./table";

function falloff() {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 128;
  const ctx = canvas.getContext("2d")!;
  const gradient = ctx.createRadialGradient(64, 64, 0, 64, 64, 64);
  for (const [r, a] of [[0, 1], [.25, .7], [.6, .22], [1, 0]]) gradient.addColorStop(r, 'rgba(255,255,255,' + a + ')');
  ctx.fillStyle = gradient;
  ctx.fillRect(0, 0, 128, 128);
  return Texture.from(canvas);
}

// Light and atmosphere live in map space, including the wick on the far table.
export class Camp {
  private readonly placement: NonNullable<NonNullable<Table["art"]["camp"]>["lamp_placement"]>;
  private readonly lampInset: number;
  readonly air = new Container();
  readonly paper: Parchment;
  readonly ruler: Ruler;
  readonly light = { x: 0, y: 0, intensity: 0 };
  private readonly reduced = matchMedia("(prefers-reduced-motion: reduce)");
  private readonly soft = falloff();
  private readonly shades = [0, 1, 2].map(() => this.spot(this.air, 0x341508, 600, 4600, false));
  private readonly far = this.air.addChild(new Container());
  private readonly lamp = this.air.addChild(new Container());
  private readonly bronze = new Sprite();
  private readonly plume: Sprite[];
  private readonly dust: Sprite[];
  private readonly nearFlame: Container;
  private readonly farFlame: Container;
  private readonly wick: Vec2;
  private lit = true;
  private heat = 1;
  private smoke = 3;
  private focus = "";
  private time = 0;
  private hitRadius = 0;
  private last = performance.now();

  constructor(table: Table, private readonly map: { width: number; height: number }, texture: Texture, private readonly desk: TableSurface) {
    const art = table.art.camp!;
    this.wick = art.battle_wick;
    this.far.visible = table.desk?.battle_flame !== false;
    this.paper = new Parchment(texture, map.width, map.height, this.soft, table.desk?.weight);
    this.ruler = new Ruler(art.compass, table.northAtBottom);
    this.farFlame = this.flame(this.far);
    this.lamp.visible = false;
    // Keep the flame, smoke and contact shadow in the same local space as the bronze.
    const placement = this.placement = art.lamp_placement ?? { x: .72, offset_y: 67, width: 310, wick_right: false };
    this.lamp.scale.set(placement.width / 310);
    // Only the bronze rotates. Fire and rising smoke stay upright above the wick.
    this.bronze.angle = placement.angle ?? 0;
    const cos = Math.cos(this.bronze.rotation), sin = Math.sin(this.bronze.rotation);
    const extent = Math.max(.25, .4 * Math.abs(sin) + .1);
    this.lampInset = placement.offset_y + placement.width * extent + 12;
    const shadow = this.spot(this.lamp, 0x160900, 435, 222, false);
    shadow.rotation = this.bronze.rotation;
    shadow.position.set(10, 21);
    this.lamp.addChild(this.bronze);
    this.bronze.anchor.set(.5);
    void table.lamp?.decode().then(() => {
      if (this.lamp.destroyed) return;
      this.bronze.texture = Texture.from(table.lamp!);
      this.bronze.scale.set(310 / this.bronze.texture.width);
      if (placement.wick_right) this.bronze.scale.x *= -1;
      this.lamp.visible = true;
    }).catch(() => console.warn("Lamp unavailable"));
    this.nearFlame = this.flame(this.lamp);
    const wick = placement.wick_right ? 132 : -132;
    this.nearFlame.position.set(wick * cos - sin, wick * sin + cos);
    this.plume = Array.from({ length: 12 }, () => this.spot(this.lamp, 0xe4decd, 30, 42, false));
    this.dust = Array.from({ length: 46 }, (_, i) => this.spot(this.air, 0xffedbd, 7 + i % 8, 7 + i % 8));
  }

  /** On wide desks the lamp can sit beside the parchment, freeing the
   * full height for the field. Layout changes only when the viewport fits. */
  fitMargins(width: number, height: number) {
    const p = this.placement;
    const margin = 44;
    const sideSpace = (width * (this.map.height + 2 * margin) / height - this.map.width) / 2;
    if (p.beside && sideSpace >= p.width) {
      this.lamp.position.set(-p.width * .49, this.lampInset);
      return { top: margin, bottom: margin };
    }
    const top = p.edge === "top";
    this.lamp.position.set(this.map.width * p.x, top ? -p.offset_y : this.map.height + p.offset_y);
    return top ? { top: this.lampInset, bottom: margin } : { top: margin, bottom: this.lampInset };
  }

  private spot(parent: Container, tint: number, width: number, height: number, add = true) {
    const s = parent.addChild(new Sprite(this.soft));
    s.anchor.set(.5);
    s.setSize(width, height);
    s.tint = tint;
    if (add) s.blendMode = "add";
    return s;
  }

  private flame(parent: Container) {
    const fire = parent.addChild(new Container());
    this.spot(fire, 0xff7818, 1320, 1130).alpha = .31;
    this.spot(fire, 0xff8a16, 420, 390).alpha = .57;
    this.spot(fire, 0xffc553, 115, 118).y = -18;
    const tongue = fire.addChild(new Graphics());
    for (const [w, h, color] of [[18, 72, 0xffac18], [13, 56, 0xfff19a], [8, 34, 0xffffff]]) {
      tongue.moveTo(0, 4).bezierCurveTo(-w, 4, -w, -h * .44, 4, -h)
        .bezierCurveTo(1, -h * .55, w * 1.5, -6, 0, 4).fill(color);
    }
    return fire;
  }

  private overLamp(p: Vec2) {
    if (!this.lamp.visible) return false;
    const scale = this.lamp.scale.y;
    const dx = (p.x - this.lamp.x) / scale, dy = (p.y - this.lamp.y) / scale;
    const angle = this.bronze.rotation;
    const x = dx * Math.cos(angle) + dy * Math.sin(angle);
    const y = dy * Math.cos(angle) - dx * Math.sin(angle);
    return Math.hypot(x, y) <= Math.max(78, this.hitRadius / scale)
      || (Math.abs(x) <= 156 && Math.abs(y) <= Math.max(38, this.hitRadius / scale));
  }

  hint(p?: Vec2) {
    this.focus = "";
    if (p && this.ruler.over(p, this.hitRadius)) {
      this.focus = "compass";
      return this.ruler.hint();
    }
    if (this.ruler.active) return this.ruler.hint(p && this.onMap(p) ? p : undefined);
    if (!p) return "";
    if (this.overLamp(p)) {
      this.focus = "lamp";
      return this.lit ? "Snuff oil lamp" : "Light oil lamp";
    }
    const i = this.paper.weightAt(p, this.hitRadius);
    if (i < 0) return "";
    this.focus = String(i);
    return this.paper.hint(i);
  }

  private onMap(p: Vec2) {
    return p.x >= 0 && p.y >= 0 && p.x <= this.map.width && p.y <= this.map.height;
  }

  click(p: Vec2) {
    if (this.ruler.over(p, this.hitRadius)) this.ruler.toggle();
    else if (this.ruler.active) {
      if (this.onMap(p)) this.ruler.mark(p);
    } else if (this.overLamp(p)) {
      this.lit = !this.lit;
      this.smoke = this.lit ? 3 : 0;
    } else {
      const i = this.paper.weightAt(p, this.hitRadius);
      if (i < 0) return false;
      this.paper.toggle(i);
    }
    return true;
  }

  draw(zoom: number, paused: boolean) {
    this.hitRadius = 15 / zoom;
    const now = performance.now();
    const still = this.reduced.matches || paused;
    const dt = still ? 0 : Math.min(.09, (now - this.last) / 1000);
    this.last = now;
    const t = this.time += dt;
    const wind = .58 + .27 * Math.sin(.84 * t) + .15 * Math.sin(2.25 * t);
    this.paper.update(t, dt, wind, still, this.focus);
    this.ruler.draw(zoom, this.focus === "compass");
    this.shades.forEach((s, i) => {
      s.rotation = .48 + .04 * wind;
      s.position.set((i - .52) * this.map.width * .64 + 115 * Math.sin(t * .41 + i) + wind * 60, this.map.height / 2);
      s.alpha = .12 + .05 * Math.sin(t * .71 + i);
    });
    this.dust.forEach((s, i) => {
      const age = (i * .618 + t / (8 + i % 9)) % 1;
      s.visible = !this.reduced.matches;
      s.position.set((i * 773 % this.map.width) + age * 180 - 90 + 38 * wind, (i * 467 % this.map.height) + 80 - 160 * age);
      s.alpha = .63 * Math.sin(age * Math.PI) ** 2 * (.67 + .33 * Math.sin(t * 2 + i));
    });

    const flicker = (u: number) => .88 + .08 * Math.sin(u * 12) + .05 * Math.sin(u * 19.1) + .055 * Math.sin(u * 6.3);
    const sway = (wind - .55) * .48 + .085 * Math.sin(t * 9.7);
    this.heat += (Number(this.lit) - this.heat) * (still ? 1 : 1 - Math.exp(-dt * 16));
    const fire = this.nearFlame;
    fire.alpha = flicker(t) * this.heat;
    fire.scale.y = fire.alpha;
    fire.rotation = sway;
    this.bronze.tint = this.focus === "lamp" ? 0xffe3a1 : 0xffffff;
    this.light.x = this.lamp.x + (fire.x + sway * 65) * this.lamp.scale.x;
    this.light.y = this.lamp.y + fire.y * this.lamp.scale.y;
    this.light.intensity = this.lamp.visible ? fire.alpha : 0;
    this.smoke = still ? 3 : this.smoke + dt;
    this.plume.forEach((s, i) => {
      const age = this.smoke - i * .07;
      s.visible = age > 0 && age < 1.45;
      if (!s.visible) return;
      s.position.set(fire.x + age * 75 * wind + 13 * Math.sin(age * 7), fire.y - age * 130);
      s.setSize(16 + age * 50, 32 + age * 48);
      s.alpha = .23 * (1 - age / 1.45);
    });
    const far = this.desk.fromTopRight(this.wick.x, this.wick.y);
    this.far.position.set(far.x, far.y);
    this.far.alpha = this.desk.battleLight;
    this.farFlame.rotation = sway * .65;
    this.farFlame.alpha = flicker(t + 1);
    this.farFlame.scale.set(far.scale * .7, far.scale * .7 * this.farFlame.alpha);
  }
}
