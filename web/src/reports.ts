import { Graphics } from "pixi.js";
import type { CouncilReport } from "./battles";
import { esc } from "./hud";
import { elapsed, reportArea } from "./recon";
import { turnPoint } from "./orientation";
import type { BattleView } from "./view/battle";
import "./reports.css";

function scene(cell: number) {
  const position = (cell % 2) * 100 + "% " + Math.floor(cell / 2) * 50 + "%";
  return `<i class="report-scene" style="background-position:${position}"></i>`;
}

/** Opening testimony is private to this viewer. The sketch is an area the
 * scout described, never a target, unit ID or live report from the engine. */
export class Reports {
  private readonly mark = new Graphics();
  private readonly tray = document.getElementById("reports")!;
  private readonly cards: HTMLButtonElement[] = [];
  private readonly preview = document.createElement("div");
  private readonly dialog = document.createElement("dialog");
  private selected?: CouncilReport;
  private pinned?: CouncilReport;

  constructor(private readonly view: BattleView, private readonly entries: CouncilReport[],
              private readonly viewer: number, private readonly arrange: () => void) {
    view.notes.addChild(this.mark);
    const gallery = document.createElement("div");
    gallery.className = "report-gallery";
    this.preview.className = "report-preview";
    this.preview.setAttribute("aria-live", "polite");
    this.tray.append(this.preview, gallery);
    for (const entry of entries) {
      const card = document.createElement("button");
      card.innerHTML = scene(entry.scene) + `<span>${esc(entry.title)}</span>`;
      card.onclick = () => {
        this.selected = this.selected === entry ? undefined : entry;
        this.refresh();
        this.highlight(true);
      };
      this.cards.push(card);
      gallery.append(card);
    }
    this.dialog.id = "field-report";
    this.dialog.setAttribute("aria-labelledby", "report-title");
    this.dialog.onclick = e => { if (e.target === this.dialog) this.dialog.close(); };
    document.getElementById("app")!.append(this.dialog);
    this.refresh();
  }

  select(index: number) {
    this.selected = this.entries[index];
    this.refresh();
    this.highlight(true);
  }

  private refresh() {
    const entry = this.selected;
    this.cards.forEach((card, i) => {
      card.setAttribute("aria-pressed", String(entry === this.entries[i]));
      card.classList.toggle("pinned", this.entries[i] === this.pinned);
    });
    if (!entry) {
      const table = this.view.table!.art;
      const index = table.portraits!.generals[this.viewer];
      this.preview.innerHTML = `<span class="painting"><i style="background-position:${index % 4 * 100 / 3}% ${Math.floor(index / 4) * 100 / 3}%"></i></span>
        <div><small>War council</small><strong>${esc(table.commanders[this.viewer])}</strong>
        <button>Arrange army &rsaquo;</button></div>`;
      this.preview.querySelector("button")!.onclick = this.arrange;
      return;
    }
    const intel = entry.intel === undefined ? undefined : this.view.info.briefing[entry.intel];
    const source = intel ? `${intel.by} · ${elapsed(intel.age)} ago` : entry.intel === undefined ? entry.source : "War council";
    const detail = intel ? [
      `Within ${Math.round(intel.error)} m`,
      `${intel.blocks.join("–")} possible formations`,
      intel.men ? `${intel.men.join("–")} troops` : "Strength unknown",
    ].join(" · ") : "";
    this.preview.innerHTML = `<div><small>${esc(source)}</small><p>${esc(entry.brief)}</p>
      <div><button aria-haspopup="dialog">Full report &rsaquo;</button>
      <button aria-pressed="${this.pinned === entry}">${this.pinned === entry ? "Unpin" : "Pin area"}</button></div></div>`;
    const [read, pin] = this.preview.querySelectorAll("button");
    read.onclick = () => {
      this.dialog.innerHTML = `<article><div class="report-plate">${scene(entry.scene)}</div>
        <div class="report-letter"><small>${esc(source)} · Before battle</small>
        <h2 id="report-title">${esc(entry.title)}</h2><p>${esc(entry.detail)}</p>
        ${detail ? `<div class="report-confidence">${esc(detail)}</div>` : ""}
        <button autofocus>Back to the table</button></div></article>`;
      this.dialog.querySelector("button")!.onclick = () => this.dialog.close();
      this.dialog.showModal();
    };
    pin.onclick = () => {
      this.pinned = this.pinned === entry ? undefined : entry;
      this.refresh();
      this.preview.querySelector<HTMLButtonElement>("[aria-pressed]")!.focus();
      this.highlight(false);
    };
  }

  show(active: boolean) {
    if (!active) this.dialog.close();
    this.tray.hidden = !active;
    this.highlight(false);
  }

  finish() {
    this.selected = this.pinned = undefined;
    this.show(false);
  }

  private highlight(locate: boolean) {
    const report = (!this.tray.hidden && this.selected) || this.pinned;
    const ink = this.mark.clear();
    if (!report) return;
    const v = this.view;
    const intel = report.intel === undefined ? undefined : v.info.briefing[report.intel];
    const area = report.intel === undefined ? report.area : intel && reportArea(intel, report);
    if (!area) return;
    const { rx, ry } = area;
    const { x, y } = !intel && v.table?.northAtBottom ? turnPoint(v.info.map, area) : area;
    if (locate) {
      const w = v.app.screen.width, h = v.app.screen.height;
      if (rx * 2 * v.zoom > w || ry * 2 * v.zoom > h) v.fit();
      if (Math.abs(x*v.zoom + v.tx - w/2) + rx*v.zoom > w/2 ||
          Math.abs(y*v.zoom + v.ty - h/2) + ry*v.zoom > h/2) {
        v.pan(w/2 - x*v.zoom - v.tx, h/2 - y*v.zoom - v.ty);
      }
    }
    // A second, lighter stroke catches the join of the hand-drawn oval.
    const color = 0x733114;
    ink.ellipse(x, y, rx, ry).fill({ color: 0xffc246, alpha: .15 });
    for (const pass of [0, 1]) {
      for (let i = 0; i <= 96; i++) {
        const a = (i / 96) * (pass ? 3.6 : 6.48) - .6;
        const dx = (rx + pass*9 + 4*Math.sin(5*a)) * Math.cos(a);
        const dy = (ry + pass*5 + 3*Math.cos(4*a)) * Math.sin(a);
        if (!i) ink.moveTo(x+dx, y+dy);
        else ink.lineTo(x+dx, y+dy);
      }
      ink.stroke({ color, width: pass ? 3 : 6, alpha: pass ? .52 : .9, cap: "round" });
    }
  }
}
