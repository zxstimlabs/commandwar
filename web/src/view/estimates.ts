import type { ContactTable } from "./battle";
import { Container, Graphics, Sprite, Texture } from "pixi.js";
import type { Estimate } from "../protocol";
import type { TableArt } from "../battles";

/** A wash and a single ink symbol for an entire uncertain sector. Neither
 * the pattern nor the symbol varies with the number of reports behind it. */
function wash(color: string) {
  const paper = document.createElement("canvas");
  paper.width = 480;
  paper.height = 260;
  const g = paper.getContext("2d")!;
  g.translate(240, 130);
  g.scale(2, 1);
  const stain = g.createRadialGradient(0,0,6,0,0,120);
  stain.addColorStop(0, color + "83");
  stain.addColorStop(.65, color + "57");
  stain.addColorStop(1, color + "00");
  g.fillStyle = stain;
  g.fillRect(-120,-120,240,240);
  g.strokeStyle = color;
  g.globalAlpha = .23;
  for (let i = -9; i <= 9; i++) {
    const h = Math.sqrt(100 - i*i) * 7.4;
    g.beginPath();
    g.moveTo(i*9 - h*.35, h);
    g.lineTo(i*9 + h*.35, -h);
    g.stroke();
  }
  g.globalAlpha = .76;
  g.setLineDash([11,6,3,5]);
  g.lineWidth = 2.2;
  g.beginPath();
  for (let i=0; i<=100; i++) {
    const a = i*Math.PI/50;
    g.lineTo((97 + 4*Math.sin(a*5))*Math.cos(a), (91 + 4*Math.cos(a*7))*Math.sin(a));
  }
  g.stroke();
  return Texture.from(paper);
}

function sigil(color: string, emblem?: string) {
  const paper = document.createElement("canvas");
  paper.width = 240;
  paper.height = 160;
  const g = paper.getContext("2d")!;
  g.translate(120,80);
  g.scale(2.7,2.7);
  g.lineJoin = "round";
  g.strokeStyle = "#ffe4ac";
  g.lineWidth = 3;
  g.fillStyle = color;
  if (emblem) {
    const path = new Path2D(emblem);
    g.translate(-9,0);
    g.stroke(path);
    g.fill(path, "evenodd");
    g.translate(34,1);
  }
  g.font = "italic bold 39px Georgia,serif";
  g.textAlign = "center";
  g.strokeText("?",0,13);
  g.fillText("?",0,13);
  return Texture.from(paper);
}

export class Estimates extends Container {
  private readonly textures = new Map<string, Texture>();
  private readonly marks: { area: Sprite; sign: Sprite }[] = [];
  private areas: Estimate[] = [];
  private previous = new Map<number, Estimate>();
  private tracked = new Set<number>();
  private readonly ink = new Graphics();
  private readonly reduced = matchMedia("(prefers-reduced-motion: reduce)");
  private splits: { parent: Estimate; x: number; y: number; at: number }[] = [];

  // Trace the change of interpretation once. The formation itself stays
  // at the reported position, so the ink cannot imply a charge or a route.
  receive(areas: Estimate[], contacts: ContactTable, battle: boolean) {
    const next = new Set<number>();
    const remember = (id: number, from: number, x: number, y: number) => {
      next.add(id);
      if (!battle || from < 0 || this.tracked.has(id) || this.reduced.matches) return;
      const parent = this.previous.get(from);
      if (parent) this.splits.push({ parent, x, y, at: performance.now() });
    };
    for (const a of areas) remember(a.contact, a.from, a.x, a.y);
    for (const id of contacts.ids()) remember(id, contacts.get(id, "from"), contacts.get(id, "x"), contacts.get(id, "y"));
    this.previous = new Map(areas.map(a => [a.contact, a]));
    this.tracked = next;
    this.areas = areas;
    if (!battle) this.splits = [];
  }


  constructor(private readonly art: TableArt, private readonly colors: string[]) {
    super();
    this.addChild(this.ink);
  }

  private texture(key: string, create: () => Texture) {
    const cached = this.textures.get(key);
    if (cached) return cached;
    const texture = create();
    texture.source.autoGenerateMipmaps = true;
    this.textures.set(key, texture);
    return texture;
  }

  at(x: number, y: number) {
    let nearest: Estimate | undefined;
    let best = 1;
    for (const area of this.areas) {
      const distance = ((x-area.x)/area.rx)**2 + ((y-area.y)/area.ry)**2;
      if (distance <= best) { nearest = area; best = distance; }
    }
    return nearest;
  }

  update(areas: Estimate[], zoom: number) {
    const now = performance.now();
    this.ink.clear();
    this.splits = this.splits.filter(s => now - s.at < 950);
    for (const { parent, x, y, at } of this.splits) {
      const t = (now - at) / 950, k = 1 - (1 - t) ** 4;
      const color = this.colors[parent.side];
      this.ink.ellipse(parent.x + (x - parent.x)*k, parent.y + (y - parent.y)*k,
        parent.rx * (1-k) + 60*k, parent.ry * (1-k) + 42*k)
        .stroke({ color, width: 2/zoom, alpha: Math.sin(Math.PI*t)*.7 });
    }
    for (let i = 0; i < areas.length; i++) {
      const e = areas[i];
      const color = this.colors[e.side];
      const a = this.texture(color, () => wash(color));
      const b = this.texture(color + e.tag, () => sigil(color, this.art.emblems[e.tag]));
      if (!this.marks[i]) {
        const area = this.addChildAt(new Sprite(a), 0);
        const sign = this.addChild(new Sprite(b));
        area.anchor.set(.5);
        sign.anchor.set(.5);
        this.marks.push({area, sign});
      }
      const {area, sign} = this.marks[i];
      area.texture = a;
      sign.texture = b;
      area.visible = sign.visible = true;
      area.position.set(e.x, e.y);
      sign.position.copyFrom(area.position);
      area.setSize(e.rx*2.5, e.ry*2.8);
      sign.setSize(Math.min(210, 50/zoom), Math.min(140, 33/zoom));
      area.alpha = e.stale ? .45 : .9;
      sign.alpha = e.stale ? .55 : 1;
    }
    for (let i = areas.length; i < this.marks.length; i++) {
      this.marks[i].area.visible = this.marks[i].sign.visible = false;
    }
  }
}
