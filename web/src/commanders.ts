import type { BattleInfo } from "./generated/BattleInfo";
import type { Command } from "./generated/Command";
import type { Task } from "./generated/Task";
import type { Trigger } from "./generated/Trigger";
import type { Vec2 } from "./generated/Vec2";
import { fieldIndex } from "./protocol";
import type { UnitTable } from "./view/battle";

// Numeric task codes in the WASM leader table. Commands use the string keys.
const tasks: Task[] = ["Hold", "Advance", "Attack", "Screen", "HoldBack", "Reserve", "Withdraw"];
const labels: Record<Task, string> = {
  Hold: "Hold area", Advance: "Advance to line", Attack: "Attack objective",
  Screen: "Screen sector", HoldBack: "Hold flank back", Reserve: "Wait in reserve", Withdraw: "Withdraw",
};
const fields = ["x", "y", "age", "by", "task", "ax", "ay", "waiting", "pending", "eta"] as const;
type Report = Record<typeof fields[number], number>;
const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const coords = (p: Vec2) => `${Math.round(p.x)}, ${Math.round(p.y)} m`;

export interface CommandMap {
  reports: Report[];
  selected: number | null;
  objective: Vec2 | null;
  watch: Vec2 | null;
  radius: number;
}

/** Keep the editable draft separate from the last report. Indices in the
 * picture are viewer-local slots. Commands and events use global leader IDs. */
export class Commanders {
  readonly map: CommandMap = { reports: [], selected: null, objective: null, watch: null, radius: 0 };
  private readonly index;
  private readonly form = el<HTMLFormElement>("directive");
  private readonly task = el<HTMLSelectElement>("task");
  private readonly trigger = el<HTMLSelectElement>("trigger");
  private readonly signal = el<HTMLSelectElement>("call");
  private readonly minute = el<HTMLInputElement>("minute");
  private readonly radius = el<HTMLInputElement>("radius");
  private readonly buttons: HTMLButtonElement[] = [];
  private readonly calls: HTMLButtonElement[] = [];
  private tick = 0;
  private pickingWatch = false;
  private finished = false;

  constructor(
    private readonly info: BattleInfo,
    viewer: number,
    private readonly layout: string[],
    private readonly spectate: boolean,
    private readonly send: (cmd: Command) => void,
    private readonly clearSelection: () => void,
    private readonly log: (text: string) => void,
  ) {
    this.index = fieldIndex(layout, fields);
    if (!info.leaders.length) return;
    el("commands").hidden = false;
    el("commands").style.setProperty("--army-color", info.sides[viewer].color);
    for (const [i, leader] of info.leaders.entries()) {
      const button = document.createElement("button");
      button.innerHTML = "<b></b><span></span><small></small>";
      button.children[0].textContent = String(i + 1);
      button.children[1].textContent = leader.name;
      button.onclick = () => this.select(i);
      this.buttons.push(button);
      el("roster").append(button);
    }
    for (const t of tasks) this.task.add(new Option(labels[t], t));
    if (!info.signals.length) this.trigger.querySelector('[value="Signal"]')?.remove();
    for (const signal of info.signals) {
      this.signal.add(new Option(signal.name, String(signal.id)));
      const button = document.createElement("button");
      button.textContent = signal.name;
      button.title = `Send via ${info.links[signal.link].name} to commanders in reach`;
      button.onclick = () => this.send({ type: "Signal", signal: signal.id });
      this.calls.push(button);
      el("calls").append(button);
    }
    this.minute.max = String(Math.floor((info.max_ticks - 1) * info.tick_secs / 60));
    this.radius.max = String(Math.ceil(Math.hypot(info.map.width, info.map.height)));
    this.trigger.onchange = () => {
      this.pickingWatch = false;
      this.map.watch = null;
      this.syncDraft();
    };
    this.radius.oninput = () => this.syncDraft();
    el("objective").onclick = () => { this.pickingWatch = false; this.syncDraft(); };
    el("watch-point").onclick = () => { this.pickingWatch = true; this.syncDraft(); };
    el("cancel-directive").onclick = () => this.close();
    this.form.onsubmit = (event) => {
      event.preventDefault();
      this.submit();
    };
  }

  select(slot: number) {
    if (this.finished || this.spectate) return;
    if (this.map.selected === slot) return this.close();
    this.clearSelection();
    this.close();
    this.map.selected = slot;
    this.form.reset();
    this.minute.value = String(Math.min(Number(this.minute.max), Math.floor(this.tick * this.info.tick_secs / 60) + 5));
    this.form.hidden = false;
    this.buttons[slot].setAttribute("aria-pressed", "true");
    el("app").classList.add("directing");
    this.syncDraft();
    el("commands").scrollIntoView({ block: "nearest" });
  }

  close() {
    if (this.map.selected !== null) this.buttons[this.map.selected].setAttribute("aria-pressed", "false");
    this.map.selected = this.map.watch = this.map.objective = null;
    this.map.radius = 0;
    this.pickingWatch = false;
    this.form.hidden = true;
    el("app").classList.remove("directing");
  }

  draftScreen(p: Vec2) {
    let slot = -1, distance = Infinity;
    this.map.reports.forEach((r, i) => {
      const d = Math.hypot(r.x - p.x, r.y - p.y);
      if (d < distance) {
        slot = i;
        distance = d;
      }
    });
    if (slot < 0) return this.news("No commander has reported a position.");
    this.select(slot);
    this.task.value = "Screen";
    this.point(p);
  }

  point(p: Vec2) {
    const { width, height } = this.info.map;
    if (p.x < 0 || p.y < 0 || p.x >= width || p.y >= height) {
      this.news("Choose a point inside the map.");
      return;
    }
    const at = { x: Math.floor(p.x), y: Math.floor(p.y) };
    if (this.pickingWatch) this.map.watch = at;
    else this.map.objective = at;
    this.pickingWatch = false;
    this.syncDraft();
  }

  private syncDraft() {
    const kind = this.trigger.value;
    for (const [key, field] of [["At", this.minute], ["Signal", this.signal], ["EnemyNear", this.radius]] as const) {
      field.disabled = field.parentElement!.hidden = kind !== key;
    }
    const { objective, watch } = this.map;
    this.map.radius = kind === "EnemyNear" && this.radius.validity.valid ? this.radius.valueAsNumber : 0;
    el("objective").textContent = objective ? `Objective · ${coords(objective)}` : "Pick a point on the map";
    el("objective").setAttribute("aria-pressed", String(!this.pickingWatch));
    el("watch-point").hidden = kind !== "EnemyNear";
    el("watch-point").textContent = watch ? `Watch · ${coords(watch)}` : "Watch objective · change point";
    el("watch-point").setAttribute("aria-pressed", String(this.pickingWatch));
    el("trigger-help").textContent = this.pickingWatch ? "Click the map to set the centre of the watch area."
      : kind === "EnemyNear" ? "Starts when the commander spots an enemy in the circle."
      : kind === "Signal" ? "Send the signal during battle to release this directive."
      : kind === "At" ? "Minutes from the start of battle. Late orders start on receipt."
      : "Replaces the current task and clears waiting directives.";
    el<HTMLButtonElement>("send-directive").disabled = !objective || this.pickingWatch;
  }

  private submit() {
    const { selected, objective, watch, radius } = this.map;
    if (selected === null || !objective || this.spectate || this.finished || this.pickingWatch) return;
    let trigger: Trigger | undefined;
    switch (this.trigger.value) {
      case "At": {
        const tick = Math.ceil(this.minute.valueAsNumber * 60 / this.info.tick_secs);
        if (tick <= this.tick) return this.news("Choose a future battle minute.");
        trigger = { kind: "At", tick };
        break;
      }
      case "Signal": trigger = { kind: "Signal", signal: Number(this.signal.value) }; break;
      case "EnemyNear": trigger = { kind: "EnemyNear", at: watch ?? objective, radius }; break;
    }
    this.send({
      type: "Direct", leader: this.info.leaders[selected].id,
      directive: { task: this.task.value as Task, at: objective, trigger, width: 0, facing: { x: 0, y: 0 } },
    });
    this.close();
  }

  news(message: string) {
    el("command-news").textContent = message;
  }

  update(data: Float32Array, units: UnitTable, tick: number, phase: string) {
    if (!this.buttons.length) return;
    this.tick = tick;
    this.finished = phase === "Ended";
    if (this.finished && this.map.selected !== null) this.close();
    el("signals").hidden = !this.calls.length || this.spectate || phase !== "Battle";
    const counts = this.buttons.map(() => 0);
    this.info.units.forEach((_, i) => {
      const slot = units.get(i, "cmd");
      if (slot >= 0 && !units.get(i, "gone")) counts[slot]++;
    });
    this.buttons.forEach((button, slot) => {
      const r = {} as Report;
      for (const f of fields) r[f] = data[slot * this.layout.length + this.index[f]];
      const old = this.map.reports[slot];
      this.map.reports[slot] = r;
      const leader = this.info.leaders[slot];
      const task = labels[tasks[r.task]];
      const status = !Number.isFinite(r.x) ? "No report" : r.eta >= 0 ? `En route · ${r.eta}s`
        : r.pending ? "Awaiting reply" : r.waiting ? `${r.waiting} waiting` : task ?? "No directive";
      const text = `${counts[slot]} ${counts[slot] === 1 ? "block" : "blocks"} · ${status}`;
      if (button.lastChild!.textContent !== text) button.lastChild!.textContent = text;
      button.disabled = this.finished || this.spectate;
      if (old && task && (old.task !== r.task || old.ax !== r.ax || old.ay !== r.ay)) {
        this.log(`${leader.name} · ${task} at ${coords({ x: r.ax, y: r.ay })}.`);
      }
      if (old && r.waiting > old.waiting) {
        this.log(`${leader.name} · ${r.waiting} ${r.waiting === 1 ? "directive" : "directives"} awaiting a trigger.`);
      }
      if (this.map.selected === slot) {
        const superior = this.info.leaders.find((l) => l.id === leader.superior);
        const source = r.by < 0 ? "In sight" : `Report ${r.age}s old`;
        const report = [
          superior?.name, Number.isFinite(r.x) ? source : "No report",
          task && `${task} at ${coords({ x: r.ax, y: r.ay })}`,
        ].filter(Boolean).join(" · ");
        if (el("report").textContent !== report) el("report").textContent = report;
      }
    });
  }
}
