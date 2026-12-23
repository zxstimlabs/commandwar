import { Container, Graphics, Text } from "pixi.js";
import { bearing } from "../orientation";
import type { Vec2 } from "../generated/Vec2";

/** A compass bearing and distance on the player's copy of the map. */
export class Ruler extends Container {
  private readonly ink = this.addChild(new Graphics());
  private readonly readout = this.addChild(new Text({
    text: "", style: { fontFamily: "system-ui", fontSize: 13, fontWeight: "600", fill: 0xfff5d6 }, resolution: 2,
  }));
  private start?: Vec2;
  private end?: Vec2;
  private preview?: Vec2;
  active = false;

  constructor(private readonly compass: Vec2, private readonly northAtBottom: boolean) {
    super();
    this.readout.anchor.set(.5);
  }

  over(p: Vec2, hitRadius: number) {
    return Math.hypot(p.x - this.compass.x, p.y - this.compass.y) < Math.max(87, hitRadius);
  }

  toggle() {
    this.active = !this.active;
    this.start = this.end = this.preview = undefined;
  }

  mark(p: Vec2) {
    if (!this.start || this.end) {
      this.start = p;
      this.end = undefined;
    } else this.end = p;
    this.preview = p;
  }

  hint(p?: Vec2) {
    this.preview = p;
    if (!this.active) return "Compass · Measure distance and bearing";
    if (!this.start) return "Choose a starting point · Esc to close";
    return this.end ? "Click to measure again · Esc to close" : "Choose an end point · Esc to close";
  }

  draw(zoom: number, focus: boolean) {
    const g = this.ink.clear();
    this.readout.visible = false;
    if (this.active || focus) {
      g.circle(this.compass.x, this.compass.y, 90).stroke({ color: 0x68350c, width: 2 / zoom });
    }
    const a = this.start, b = this.end ?? this.preview;
    if (!this.active || !a) return;
    const px = 1 / zoom;
    const pin = (p: Vec2) => g.circle(p.x, p.y, 5 * px).fill(0xffdc88).stroke({ color: 0x321c0d, width: 2 * px });
    if (!b || (a.x === b.x && a.y === b.y)) {
      pin(a);
      return;
    }
    const dx = b.x - a.x, dy = b.y - a.y;
    const d = Math.hypot(dx, dy);
    const degrees = bearing(dx, dy, this.northAtBottom);
    for (const [color, weight] of [[0x321c0d, 4], [0xffdf95, 1.6]]) {
      g.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ color, width: weight * px });
    }
    pin(a);
    pin(b);
    this.readout.text = Math.round(d).toLocaleString() + " m  ·  " + degrees + "°";
    this.readout.scale.set(px);
    this.readout.position.set(a.x + dx / 2, a.y + dy / 2 - 21 * px);
    this.readout.visible = true;
    const half = this.readout.width / 2 + 9 * px;
    g.roundRect(this.readout.x - half, this.readout.y - 12 * px, half * 2, 24 * px, 4 * px).fill(0x26170e);
  }
}
