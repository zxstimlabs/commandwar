import { Container, MeshPlane, Sprite, type Texture } from "pixi.js";
import type { Vec2 } from "../generated/Vec2";
import { paperweights } from "./table";

// A free corner bends around a diagonal cylinder. Only the unoccupied margins
// curl. The centre, formation coordinates and hit testing stay on the table.
export class Parchment {
  readonly sheet: MeshPlane;
  readonly fittings = new Container();
  private readonly weights: Sprite[];
  private readonly loose = [false, false];
  private readonly travel = [0, 0];
  private readonly corners: { index: number; x: number; y: number; edge: number; depth: number }[] = [];
  private readonly gleams: Sprite[];

  constructor(texture: Texture, private readonly width: number, private readonly height: number, soft: Texture, weight?: "crescent") {
    this.sheet = new MeshPlane({ texture, verticesX: 73, verticesY: 45 });
    const w = texture.width, h = texture.height;
    this.sheet.scale.set(width / w, height / h);
    const vertices = this.sheet.geometry.positions;
    for (let index = 0; index < vertices.length; index += 2) {
      const x = vertices[index], y = vertices[index + 1];
      const depth = 174 - Math.min(x, w - x) - Math.min(y, h - y);
      if (depth > 0) this.corners.push({ index, x, y, edge: (x > w / 2 ? 1 : 0) + (y > h / 2 ? 2 : 0), depth });
    }
    this.gleams = Array.from({ length: 4 }, (_, i) => {
      const gleam = new Sprite(soft);
      gleam.anchor.set(.5);
      gleam.position.set(i & 1 ? width - 52 : 52, i & 2 ? height - 52 : 52);
      gleam.setSize(245, 90);
      gleam.rotation = (i === 0 || i === 3 ? -1 : 1) * Math.PI / 4;
      gleam.tint = 0xffda93;
      gleam.blendMode = "add";
      return this.fittings.addChild(gleam);
    });
    this.weights = paperweights(width, height, weight);
    this.fittings.addChild(...this.weights);
  }

  weightAt(p: Vec2, hitRadius: number) {
    return this.weights.findIndex(w => Math.hypot(w.x - p.x, w.y - p.y) <= Math.max(52, hitRadius));
  }

  hint(i: number) {
    return this.loose[i] ? "Replace paperweight" : "Lift paperweight";
  }

  toggle(i: number) {
    this.loose[i] = !this.loose[i];
  }

  update(time: number, dt: number, wind: number, still: boolean, focus: string) {
    for (const [i, w] of this.weights.entries()) {
      const t = this.travel[i] += ((this.loose[i] ? 1 : 0) - this.travel[i]) * (still ? 1 : 1 - Math.exp(-10 * dt));
      const direction = i === 0 ? -1 : 1;
      const hop = Math.sin(t * Math.PI);
      w.x = (i === 0 ? 14 : this.width - 14) + direction * 65 * t;
      w.y = (i === 0 ? 12 : this.height - 12) - direction * (82 * t - 14 * hop);
      w.rotation = direction * t * 1.1;
      w.setSize((focus === String(i) ? 149 : 136) + 19 * hop);
    }
    const angles = this.gleams.map((gleam, i) => {
      const free = i === 0 ? this.travel[0] : i === 3 ? this.travel[1] : 1;
      const gust = still ? 0 : Math.max(0, wind * Math.sin(time * 2.1 + i * 2.6));
      const lift = free * (.23 + .99 * gust);
      gleam.alpha = lift * .42;
      return lift;
    });
    const verts = this.sheet.geometry.positions;
    for (const { x, y, edge, depth, index } of this.corners) {
      const curvature = angles[edge] / 174;
      const angle = curvature * depth;
      const curl = curvature > .00001 ? (depth - Math.sin(angle) / curvature) / 2 : 0;
      verts[index] = x + (edge & 1 ? -curl : curl);
      verts[index + 1] = y + (edge & 2 ? -curl : curl);
    }
    this.sheet.geometry.getBuffer("aPosition").update();
  }
}
