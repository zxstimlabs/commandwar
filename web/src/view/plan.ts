import { Container, Graphics, Text } from "pixi.js";
import type { Vec2 } from "../generated/Vec2";
import type { BattleView } from "./battle";

type Tool = "quill" | "arrow" | "note" | "erase";
type Stroke = { tool: Tool; color: number; points: Vec2[]; text?: string };
const el = (id: string) => document.getElementById(id)!;

function nib(g: Graphics, a: Vec2, b: Vec2, size: number, color: number, alpha: number) {
  const theta = Math.atan2(b.y - a.y, b.x - a.x);
  const dx = Math.cos(theta) * size, dy = Math.sin(theta) * size;
  g.poly([b.x, b.y, b.x - dx - .42 * dy, b.y - dy + .42 * dx,
    b.x - dx * .69, b.y - dy * .69, b.x - dx + .42 * dy, b.y - dy - .42 * dx]).fill({ color, alpha });
}

/** Double strokes give orders a broad nib and a fine, slightly uneven edge. */
export function routeInk(g: Graphics, a: Vec2, b: Vec2, w: number, color: number, alpha: number) {
  const dx = b.x - a.x, dy = b.y - a.y;
  const mid = { x: a.x + dx * .53 - dy * .08, y: a.y + dy * .53 + dx * .08 };
  g.moveTo(a.x, a.y).quadraticCurveTo(mid.x, mid.y, b.x, b.y).stroke({ width: w, color, alpha });
  g.moveTo(a.x, a.y).quadraticCurveTo(mid.x + w * 1.5, mid.y - w * 1.6, b.x, b.y)
    .stroke({ width: w * .45, color, alpha: alpha * .8 });
  nib(g, mid, b, Math.min(w * 6, Math.hypot(dx, dy) * .38), color, alpha);
}

// A barricade inked across the front, a shield at the right end. These
// marks describe explicit Hold orders, never inferred enemy intentions.
export function guardInk(g: Graphics, p: Vec2, facing: Vec2, half: number, depth: number, color: number, px: number, progress: number) {
  const w = Math.max(2.8, px * 1.3);
  const u = (x: number, y: number) => ({
    x: p.x - facing.y * x + facing.x * (depth + y),
    y: p.y + facing.x * x + facing.y * (depth + y),
  });
  const right = half * (2 * progress - 1);
  const a = u(-half, -18), b = u(-half, 0), c = u(right, 0), d = u(right, -18);
  const bend = u(-half * .3, 7);
  g.moveTo(a.x, a.y).lineTo(b.x, b.y).quadraticCurveTo(bend.x, bend.y, c.x, c.y).lineTo(d.x, d.y)
    .stroke({ color, width: w, alpha: .94 });
  for (let x = -half + 10; x < right - 8; x += 20) {
    const l = u(x, -1), r = u(x + 6, 14 + 3 * Math.sin(x));
    g.moveTo(l.x, l.y).lineTo(r.x, r.y);
  }
  g.stroke({ color, width: w * .72, alpha: .9 });
  if (progress < 1) return;
  const { x, y } = u(half, 0), r = Math.max(15, 6 * px);
  g.moveTo(x, y - r).lineTo(x + r, y - .7 * r).quadraticCurveTo(x + r, y + .7 * r, x, y + 1.25 * r)
    .quadraticCurveTo(x - r, y + .7 * r, x - r, y - .7 * r).closePath()
    .fill(0xffe2ae).stroke({ color, width: w });
  g.moveTo(x, y - .62 * r).lineTo(x, y + .76 * r).stroke({ width: w, color });
  g.circle(x, y, r * .29).fill(color);
}

/** Paper annotations live in world coordinates and never enter the worker. */
export class PlanBook {
  readonly layer = new Container();
  private tool: Tool = "quill";
  private color = 0x422413;
  private readonly history: Stroke[][] = [[]];
  private draft?: Stroke;
  private readonly toolbar = el("ink-tools");
  private readonly editor = el("note-form") as HTMLFormElement;
  private readonly input = el("note-text") as HTMLInputElement;
  private readonly toggle = el("plan-toggle");
  private readonly undo = el("ink-undo") as HTMLButtonElement;

  constructor(private readonly view: BattleView, private readonly enter: () => void) {
    this.toggle.hidden = false;
    this.toggle.onclick = () => this.open(!this.active);
    for (const b of this.toolbar.querySelectorAll<HTMLButtonElement>("[data-pen]")) b.onclick = () => {
      this.cancel();
      this.tool = b.dataset.pen as Tool;
      this.select("pen", b);
    };
    for (const b of this.toolbar.querySelectorAll<HTMLButtonElement>("[data-ink]")) b.onclick = () => {
      this.color = Number(b.dataset.ink);
      this.select("ink", b);
    };
    el("ink-close").onclick = () => this.open(false);
    this.undo.onclick = () => this.back();
    el("note-cancel").onclick = () => this.cancel();
    this.editor.onsubmit = e => {
      e.preventDefault();
      if (this.draft && this.input.value.trim()) this.commit([...this.marks, { ...this.draft, text: this.input.value.trim() }]);
      this.cancel();
    };
  }
  get active() { return !this.toolbar.hidden; }
  get writing() { return !this.editor.hidden; }
  private get marks() { return this.history[this.history.length - 1]; }

  private select(name: string, selected: HTMLElement) {
    for (const b of this.toolbar.querySelectorAll("[data-" + name + "]")) b.setAttribute("aria-pressed", String(b === selected));
  }

  open(on: boolean) {
    this.cancel();
    if (on) this.enter();
    this.toolbar.hidden = !on;
    this.toggle.setAttribute("aria-expanded", String(on));
    this.view.app.canvas.style.cursor = on ? "var(--nib)" : "default";
  }

  cancel() {
    this.draft = undefined;
    this.editor.hidden = true;
    this.redraw();
  }

  back() {
    if (this.history.length > 1) this.history.pop();
    this.cancel();
  }

  private commit(marks: Stroke[]) {
    this.history.push(marks);
    if (this.history.length > 100) this.history.shift();
  }

  private inBounds(p: Vec2) {
    return p.x >= 0 && p.y >= 0 && p.x <= this.view.info.map.width && p.y <= this.view.info.map.height;
  }

  down(p: Vec2) {
    if (this.writing || !this.inBounds(p)) return;
    if (this.tool === "erase") {
      for (let i = this.marks.length - 1; i >= 0; i--) {
        const { points, text } = this.marks[i];
        const hit = text ? this.layer.children[i].getLocalBounds().containsPoint(p.x, p.y)
          : points.some((a, j) => {
            const b = points[j + 1] ?? a;
            const x = b.x - a.x, y = b.y - a.y;
            const k = Math.min(1, Math.max(0, ((p.x - a.x) * x + (p.y - a.y) * y) / (x * x + y * y || 1)));
            return Math.hypot(p.x - a.x - x * k, p.y - a.y - y * k) < 10 / this.view.zoom;
          });
        if (hit) {
          this.commit(this.marks.filter((_, j) => j !== i));
          this.redraw();
          break;
        }
      }
      return;
    }
    this.draft = { tool: this.tool, points: [p], color: this.color };
    if (this.tool === "note") {
      this.editor.hidden = false;
      this.editor.style.left = Math.max(5, Math.min(this.view.app.screen.width - this.editor.offsetWidth - 5, this.view.tx + p.x * this.view.zoom - 40)) + "px";
      this.editor.style.top = Math.max(54, Math.min(this.view.app.screen.height - 54, this.view.ty + p.y * this.view.zoom)) + "px";
      this.input.value = "";
      this.input.focus();
    } else this.redraw();
  }

  move(p: Vec2) {
    if (!this.draft || this.writing || !this.inBounds(p)) return;
    const pts = this.draft.points;
    const last = pts[pts.length - 1];
    if (Math.hypot(last.x - p.x, last.y - p.y) * this.view.zoom < 2) return;
    if (this.tool === "arrow") pts[1] = p;
    else pts.push(p);
    this.paint(this.layer.children[this.marks.length] as Graphics, this.draft);
  }

  up(p: Vec2) {
    if (!this.draft || this.writing) return;
    this.move(p);
    this.commit([...this.marks, this.draft]);
    this.cancel();
  }

  private mark(stroke: Stroke) {
    const { text, color, points: [a] } = stroke;
    if (text) {
      const label = new Text({ text, resolution: 2, style: {
        fontFamily: "Georgia, serif", fontSize: 43, fontStyle: "italic", fontWeight: "bold", fill: color,
        stroke: { color: 0xf6d49c, width: 3 }, wordWrap: true, wordWrapWidth: 640, breakWords: true,
      } });
      label.rotation = -.038;
      label.position.set(Math.min(a.x, this.view.info.map.width - label.width - 8),
        Math.max(10, Math.min(a.y - label.height / 2, this.view.info.map.height - label.height - 6)));
      this.layer.addChild(new Container()).addChild(label);
    } else this.paint(this.layer.addChild(new Graphics()), stroke);
  }

  private paint(g: Graphics, stroke: Stroke) {
    g.clear();
    const { points, color } = stroke;
    const a = points[0];
    if (points.length < 2) g.circle(a.x, a.y, 6).fill(color);
    else if (stroke.tool === "arrow") routeInk(g, a, points[1], 7, color, .92);
    else {
      g.moveTo(a.x, a.y);
      for (let i = 1; i < points.length; i++) {
        const p = points[i], q = points[i + 1] ?? p;
        g.quadraticCurveTo(p.x, p.y, (p.x + q.x) / 2, (p.y + q.y) / 2);
      }
      g.stroke({ width: 6, color, alpha: .9, cap: "round", join: "round" });
    }
  }

  private redraw() {
    for (const child of this.layer.removeChildren()) child.destroy({ children: true });
    for (const mark of this.marks) this.mark(mark);
    if (this.draft && !this.writing) this.mark(this.draft);
    this.undo.disabled = this.history.length < 2;
  }
}
