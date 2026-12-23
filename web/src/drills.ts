import { Graphics } from "pixi.js";
import type { Drill } from "./generated/Drill";
import type { Vec2 } from "./generated/Vec2";
import type { BattleView, UnitTable } from "./view/battle";
import { commonForms, ordersAt, destination, sharedDrill } from "./drill-plan";
import "./drills.css";

const el = <T extends HTMLElement = HTMLButtonElement>(id: string) => document.getElementById("drill-" + id) as T;
const select = (name: string) => el<HTMLSelectElement>(name);
const input = (name: string) => el<HTMLInputElement>(name);
type Line = [Vec2, Vec2];
const ink = 0x783710;

/** Drafts and copies of outgoing orders only. UnitTable.drill is the sole
 * authority for what the general has heard about execution. */
export class Drills {
  private readonly panel = el<HTMLFormElement>("editor");
  private readonly layer = new Graphics();
  private readonly sent = new Map<number, Drill>();
  private slots: number[] = [];
  private positions: Vec2[] = [];
  private line?: Line;
  private point?: Vec2;
  private start?: Vec2;
  private pointer?: Vec2;
  private tool?: "line" | "point";
  private deploying = false;
  private sending = false;
  private drafted: Drill[] = [];
  private units?: UnitTable;

  constructor(private readonly view: BattleView, tags: Record<string,string>,
              private readonly issue: (slot: number, drill: Drill | null) => void) {
    view.notes.addChild(this.layer);
    for (const [key, name] of Object.entries(tags)) select("sees").add(new Option(name, key));
    el("back").onclick = () => this.close();
    el("clear").onclick = () => this.submit(true);
    el("line").onclick = () => this.pick(this.tool === "line" ? undefined : "line");
    el("remove").onclick = () => { this.line = undefined; this.pick(); };
    el("point").onclick = () => this.pick(this.tool === "point" ? undefined : "point");
    select("then").onchange = () => this.pick(select("then").value === "Hold" || this.point ? undefined : "point");
    this.panel.oninput = () => this.sync();
    this.panel.onsubmit = e => { e.preventDefault(); this.submit(false); };
  }

  get active() { return !this.panel.hidden; }

  open() {
    if (!this.slots.length || !this.units) return;
    const info = this.view.info;
    const forms = commonForms(this.slots.map(i => info.units[i].formations));
    if (!forms.length) return;
    const form = select("form");
    form.replaceChildren(...forms.map(i => new Option(info.formations[i].name, String(i))));
    const first = this.slots[0];
    const last = sharedDrill(this.slots.map(i => this.sent.get(i)));
    const current = last?.form ?? this.units.get(first, "form");
    form.value = String(forms.includes(current) ? current : forms[0]);
    this.line = last?.when.across;
    this.point = destination(last);
    select("sees").value = last?.when.sees[0] ?? "";
    input("range").value = last ? String(last.when.within ?? "") : "300";
    select("then").value = last?.then?.kind ?? "Hold";
    input("radius").value = String(last?.then?.kind === "Guard" ? last.then.radius : 150);
    this.panel.hidden = false;
    el("clear").hidden = !this.slots.some(i => this.units!.get(i, "drill") || this.sent.has(i));
    this.pick();
  }

  close() {
    this.panel.hidden = true;
    this.start = this.pointer = this.tool = undefined;
    this.layer.clear();
    this.view.app.canvas.style.cursor = "default";
  }

  private pick(tool?: "line" | "point") {
    this.start = this.pointer = undefined;
    this.tool = tool;
    this.view.app.canvas.style.cursor = tool ? "crosshair" : "default";
    this.sync();
  }

  private onMap(p: Vec2) {
    const { width, height } = this.view.info.map;
    return p.x >= 0 && p.y >= 0 && p.x < width && p.y < height;
  }

  move(p: Vec2) {
    this.pointer = this.onMap(p) ? { x: Math.floor(p.x), y: Math.floor(p.y) } : undefined;
  }

  down(p: Vec2, button: number) {
    if (button === 2) return this.pick();
    if (button !== 0 || !this.tool) return;
    this.move(p);
    if (this.pointer) this.start = this.pointer;
  }

  up(p: Vec2) {
    const start = this.start;
    if (!start) return;
    this.start = undefined;
    this.move(p);
    if (!this.pointer) return;
    if (this.tool === "line") {
      if (Math.hypot(start.x - p.x, start.y - p.y) * this.view.zoom < 6) return;
      this.line = [start, this.pointer];
    } else this.point = this.pointer;
    this.pick();
  }

  private sync() {
    const action = select("then").value;
    const within = input("range").valueAsNumber;
    const radius = input("radius").valueAsNumber;
    const tag = select("sees").value;
    const at = this.point;
    const draft: Drill = {
      form: Number(select("form").value),
      when: { sees: tag ? [tag] : [], within: Number.isFinite(within) ? within : undefined, across: this.line },
      then: action === "Guard" && at ? { kind: "Guard", at, radius }
        : action === "Move" && at ? { kind: "Move", to: at } : { kind: "Hold" },
    };
    this.drafted = ordersAt(draft, this.positions);
    const off = this.drafted.some(d => { const p = destination(d); return p && !this.onMap(p); });
    el("line").textContent = this.line ? "Redraw line" : "Draw trigger line";
    el("line").setAttribute("aria-pressed", String(this.tool === "line"));
    el("remove").hidden = !this.line;
    el("point").hidden = action === "Hold";
    el("point").textContent = at ? `Point · ${at.x}, ${at.y}` : "Pick a point";
    el("point").setAttribute("aria-pressed", String(this.tool === "point"));
    input("radius").disabled = input("radius").parentElement!.hidden = action !== "Guard";
    el("save").textContent = this.deploying ? "Arm drill" : "Send drill";
    el("save").disabled = !!this.tool || off || !this.panel.checkValidity() || (action !== "Hold" && !at);
    el("hint").textContent = this.tool === "line" ? "Drag between two points. The ticks mark the side your troops watch."
      : this.tool === "point" ? "Click the map to mark the destination. Groups keep their spacing."
      : off ? "Part of the group would leave the map. Choose another point."
      : this.line ? "Each unit reacts once to an enemy on its side of the line, between the ends."
      : "Each unit reacts once, on its own sight. Leave distance blank for any range.";
  }

  private submit(clear: boolean) {
    if (!this.active || (!clear && el("save").disabled)) return;
    this.slots.forEach((i, j) => this.issue(i, clear ? null : this.drafted[j]));
    this.close();
  }

  remember(slot: number, d: Drill | null) {
    if (d) this.sent.set(slot, d);
    else this.sent.delete(slot);
  }

  update(units: UnitTable, selection: Set<number>, deploying: boolean, ended: boolean, sending: boolean) {
    this.sending = sending;
    const slots = [...selection];
    if (this.active && (ended || this.deploying !== deploying || slots.length !== this.slots.length ||
        slots.some((i, j) => i !== this.slots[j]))) this.close();
    this.units = units;
    this.deploying = deploying;
    this.slots = slots;
    this.positions = slots.map(i => ({ x: units.get(i, "x"), y: units.get(i, "y") }));
    if (this.active && !deploying && this.point) this.sync();
  }

  draw() {
    const g = this.layer.clear(), px = 1 / this.view.zoom;
    if (!this.units || (this.sending && !this.active)) return;
    const lines = new Set<string>();
    const preview = this.tool === "point" && this.pointer && this.drafted.length
      ? ordersAt({ ...this.drafted[0], then: { kind: "Move", to: this.pointer } }, this.positions)
      : undefined;
    this.slots.forEach((slot, j) => {
      if (this.view.waiting.has(slot)) return;
      const d = this.active ? this.drafted[j] : this.units!.get(slot, "drill") === 1 ? this.sent.get(slot) : undefined;
      if (!d) return;
      const pos = this.positions[j];
      const target = destination(preview?.[j] ?? d);
      if (target) {
        const radius = d.then?.kind === "Guard" ? d.then.radius : 0;
        if (Number.isFinite(radius) && radius > 0 && radius <= 3000)
          g.circle(target.x, target.y, radius).stroke({ color: ink, width: 1.5*px, alpha: .7 });
        g.circle(target.x, target.y, 6*px).fill(ink).stroke({ color: 0xffdfa1, width: 1.5*px });
      }
      const range = d.when.within;
      if (this.active && range && range > 0 && range <= 3000)
        g.circle(pos.x, pos.y, range).stroke({ color: ink, width: px, alpha: .55 });
      const line = this.start && this.pointer && this.tool === "line" ? [this.start, this.pointer] : d.when.across;
      if (!line) return;
      const [a,b] = line;
      const key = [a.x,a.y,b.x,b.y].join("/");
      if (lines.has(key)) return;
      lines.add(key);
      const len = Math.hypot(b.x-a.x, b.y-a.y);
      if (!len) return;
      const nx = (a.y-b.y)/len, ny = (b.x-a.x)/len;
      const sign = Math.sign((pos.x-a.x)*nx + (pos.y-a.y)*ny) || 1;
      g.moveTo(a.x,a.y).lineTo(b.x,b.y).stroke({ width: 5*px, color: 0xffdf99, alpha: .7 });
      g.moveTo(a.x,a.y).lineTo(b.x,b.y).stroke({ width: 2*px, color: ink });
      for (const p of [a,b]) g.circle(p.x,p.y,4*px).fill(ink);
      for (let t = .1; t < 1; t += .2) {
        const x = a.x + t*(b.x-a.x), y = a.y + t*(b.y-a.y);
        g.moveTo(x,y).lineTo(x + nx*sign*8*px,y + ny*sign*8*px).stroke({ width: 2*px, color: ink });
      }
    });
  }
}
