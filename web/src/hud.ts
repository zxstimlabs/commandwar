// The DOM around the map: top bar, army and selection panels, battle log, end screen.
import { drillStatus } from "./drill-plan";
import type { TableArt } from "./battles";
import type { EndReason } from "./generated/EndReason";
import type { Phase } from "./generated/Phase";
import type { SideSummary } from "./protocol";
import { SPEEDS } from "./playback";
import { STATE_NAMES } from "./view/battle";

export type LogTone = "info" | "good" | "bad" | "warn" | "quiet";

export interface SelectionDetail {
  own: boolean;
  commander?: string;
  name: string;
  type: string;
  typeKey: string;
  men: number;
  start: number;
  morale: number;
  state: number;
  order: string;
  drill?: number;
  sendingDrill?: boolean;
  courier: string | null;
  firing: string | null;
  melee: boolean;
  pressure: string;
  terrain: string;
  elevation: number;
  /** How it stands, when its type has formations. */
  formation: string | null;
  /** 0..1 each; own units only, else −1. */
  disorder: number;
  fatigue: number;
  routed: number;
  /** Missile weapon, if any, and how many each man has left of how many. */
  weapon: string | null;
  ammo: { left: number; full: number } | null;
  armor: number;
  /** For your blocks: how fresh the news is. */
  news: string | null;
  /** For an enemy contact: what your side believes, and how old it is. */
  intel: {
    source: string;
    low: number;
    high: number;
    /** Seconds since it was last seen. */
    age: number;
    /** Metres its position may be off by now. */
    error: number;
    inSight: boolean;
    lost: boolean;
    /** Sure of its type. */
    sure: boolean;
  } | null;
}

export interface HudState {
  tick: number;
  phase: Phase;
  summary: SideSummary[];
  viewer: number;
  selection: SelectionDetail[];
  portraits?: TableArt["portraits"];
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

export function esc(s: string): string {
  return s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
}

/** Battle clock: the fight opens at 10:00. */
export function clock(tick: number): string {
  const total = 10 * 3600 + tick;
  const h = Math.floor(total / 3600) % 24;
  const m = Math.floor((total % 3600) / 60);
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}:${String(total % 60).padStart(2, "0")}`;
}

const STATE_CLASS = ["steady", "shaken", "wavering", "routing"];

export class Hud {
  onSpeed: (k: number) => void = () => {};
  onPause: () => void = () => {};
  onBegin: () => void = () => {};
  private lastPhase = "";
  private lastSelection = "";
  private firstUnit?: string;

  constructor(
    title: string,
    era: string,
    description: string,
    private readonly breaksBelow: number,
  ) {
    $("title").textContent = title;
    $("era").textContent = era;
    $("briefing").textContent = description;
    $("begin").addEventListener("click", () => this.onBegin());
    $("pause").addEventListener("click", () => this.onPause());
    document.querySelectorAll<HTMLButtonElement>("#speed button[data-speed]").forEach((b) => {
      const k = Number(b.dataset.speed);
      const rate = SPEEDS[k];
      b.title = `${b.textContent} (${k + 1}) · ${rate === 1 ? "Real time" : rate + "× speed"}`;
      b.setAttribute("aria-keyshortcuts", String(k + 1));
      b.addEventListener("click", () => this.onSpeed(k));
    });
    $("help-toggle").addEventListener("click", () => $("help").classList.toggle("open"));
  }

  setSpeed(k: number, paused: boolean) {
    document.querySelectorAll<HTMLButtonElement>("#speed button[data-speed]").forEach((b) => {
      const active = Number(b.dataset.speed) === k;
      b.classList.toggle("active", active);
      b.setAttribute("aria-pressed", String(active));
    });
    $("clock").dataset.rate = paused ? "Paused" : SPEEDS[k] + "×";
    const pause = $("pause");
    pause.classList.toggle("active", paused);
    pause.textContent = paused ? "Resume" : "Pause";
    pause.title = `${pause.textContent} (Space)`;
  }

  cursor(text: string) {
    $("cursor").textContent = text;
  }

  log(tick: number, text: string, tone: LogTone) {
    const list = $("log-list");
    const li = document.createElement("li");
    li.className = tone;
    li.innerHTML = `<time>${clock(tick)}</time>${esc(text)}`;
    list.prepend(li);
    while (list.children.length > 60) list.lastChild?.remove();
  }

  update(s: HudState) {
    const phase = s.phase.phase;
    if (phase !== this.lastPhase) {
      this.lastPhase = phase;
      $("app").dataset.phase = phase;
      $("phase").textContent = phase === "Deployment" ? "Preparation" : phase === "Battle" ? "Battle" : "Ended";
      $("phase").className = `badge ${phase.toLowerCase()}`;
      $("begin").hidden = phase !== "Deployment";
      $("deploy-banner").hidden = phase !== "Deployment";
    }
    const time = $("clock");
    const caption = phase === "Deployment" ? "Before the battle"
      : `${clock(s.tick)} · ${phase === "Ended" ? Math.floor(s.tick / 60) + " min" : time.dataset.rate}`;
    if (time.textContent !== caption) time.textContent = caption;

    const own = s.summary[s.viewer];
    if (own) {
      const lost = own.killed + own.wounded + own.captured;
      const pct = Math.round(own.share * 100);
      $("army").innerHTML = `
        <h3>${esc(own.name)}</h3>
        <div class="meter"><span style="width:${pct}%"></span></div>
        <p><b>${own.men.toLocaleString()}</b> of ${own.start.toLocaleString()} men still fighting (${pct}%)</p>
        <p class="dim">Lost ${lost.toLocaleString()}: ${own.killed.toLocaleString()} killed, ${own.wounded.toLocaleString()} wounded, ${own.captured.toLocaleString()} captured</p>
        <p class="dim">The army quits the field below ${Math.round(this.breaksBelow * 100)}%.</p>`;
    }

    const key = JSON.stringify(s.selection);
    if (key !== this.lastSelection) {
      this.lastSelection = key;
      $("selection").innerHTML =
        s.selection.length === 0
          ? `<p class="dim">Click a unit to select it. Shift-drag to select several. Click your general's flag to move him.</p>`
          : s.selection.map((u) => this.unitCard(u, s.portraits)).join("");
      const first = s.selection[0]?.name;
      if (first && first !== this.firstUnit && !$("app").classList.contains("rts")) $("selection").querySelector(".card")?.scrollIntoView({ block: "nearest" });
      this.firstUnit = first;
    }
  }

  private unitCard(u: SelectionDetail, art?: TableArt["portraits"]): string {
    const cell = art && (u.intel && !u.intel.sure ? art.unknown : art.troops[u.typeKey] ?? art.unknown);
    const portrait = cell === undefined ? "" : `<i class="report-art" style="background-position:${cell % 4 * 100 / 3}% ${Math.floor(cell / 4) * 100 / 3}%"></i>`;
    const state = STATE_NAMES[u.state] ?? "";
    const strength = Math.round((u.men / u.start) * 100);
    const lines: string[] = [];
    if (u.own) {
      lines.push(`<div class="row"><span>Morale</span><div class="meter ${STATE_CLASS[u.state]}"><span style="width:${Math.round(Math.max(0, u.morale) * 100)}%"></span></div><b class="${STATE_CLASS[u.state]}">${state}</b></div>`);
      lines.push(`<p>${esc(u.order)}${u.firing ? ` · firing on ${esc(u.firing)}` : ""}${u.melee ? ` · <b class='routing'>${esc(u.pressure || "in melee")}</b>` : ""}</p>`);
      if (u.courier) lines.push(`<p class="courier">New orders arrive in ${u.courier}</p>`);
      if (u.weapon && u.ammo) {
        const { left, full } = u.ammo;
        lines.push(
          left <= 0
            ? `<p class="warn">${esc(u.weapon)}: all thrown. It will close to hand-to-hand.</p>`
            : `<p class="dim">${esc(u.weapon)}: ${Math.round(left)} of ${full} each</p>`,
        );
      }
      if (art) lines.push(`<p class="dim">Fatigue ${Math.round(100 * u.fatigue)}% · Disorder ${Math.round(100 * u.disorder)}%</p>`);
      const worn = [
        u.disorder >= 0.15 ? `${u.disorder >= 0.5 ? "badly " : ""}disordered` : "",
        u.fatigue >= 0.25 ? (u.fatigue >= 0.6 ? "exhausted" : "tired") : "",
      ].filter(Boolean);
      if (worn.length) lines.push(`<p class="warn">${esc(worn.join(" and ").replace(/^./, (c) => c.toUpperCase()))}.</p>`);
      if (u.routed > 0) lines.push(`<p class="dim">Has broken ${u.routed}× before: brittle.</p>`);
      if (u.drill) lines.push(`<p>${drillStatus(u.drill)} · Last report</p>`);
      if (u.news) lines.push(`<p class="dim">${esc(u.news)}</p>`);
    } else if (u.intel) {
      const i = u.intel;
      const round = (n: number) => (Math.round(n / 50) * 50).toLocaleString();
      const men = i.high - i.low < 50 ? `About ${round((i.low + i.high) / 2)} men` : `${round(i.low)} to ${round(i.high)} men`;
      lines.push(`<p>${men} · <b class="${STATE_CLASS[u.state]}">${state}</b></p>`);
      if (u.pressure) lines.push(`<p class="warn">${esc(u.pressure)}</p>`);
      lines.push(`<p class="dim">${esc(i.source)}</p>`);
      const ago = `${Math.floor(i.age / 60)}:${String(Math.round(i.age) % 60).padStart(2, "0")}`;
      lines.push(
        i.inSight
          ? `<p class="dim">In sight${i.error >= 25 ? `, placed to within ${Math.round(i.error / 10) * 10} m` : ""}.</p>`
          : i.lost
            ? `<p class="warn">Contact lost: last seen ${ago} ago.</p>`
            : `<p class="dim">Last seen ${ago} ago; may be ${Math.round(i.error / 10) * 10} m from there by now.</p>`,
      );
      if (!i.sure) lines.push(`<p class="dim">Its type is a guess.</p>`);
    }
    return `<div class="card ${u.own ? "own" : "enemy"}">
      ${portrait}<div class="report-summary"><h3>${esc(u.name)}</h3>
      ${u.commander ? `<p class="command-owner">Commanded by <b>${esc(u.commander)}</b></p>` : ""}
      <p class="dim">${esc(u.type)}${u.formation ? ` in ${esc(u.formation.toLowerCase())}` : ""}${u.armor > 0 ? ` · armour ${Math.round(u.armor * 100)}%` : ""}${u.terrain ? ` · ${esc(u.terrain)}, ${u.elevation.toFixed(0)} m` : ""}</p>
      ${u.own ? `<div class="row"><span>Men</span><div class="meter"><span style="width:${strength}%"></span></div><b>${u.men}</b></div>` : ""}
      </div>
      <div class="report-body">${lines.join("")}</div>
    </div>`;
  }

  showEnd(winner: number | null, reason: EndReason, viewer: number, summary: SideSummary[]) {
    const title = winner === null ? "Drawn battle" : winner === viewer ? "Victory" : "Defeat";
    const why = reason === "TimeUp" ? "Night falls on the field." : winner === null ? "Both armies are spent." : `${summary[winner === viewer ? 1 - viewer : viewer]?.name ?? "The enemy"} has quit the field.`;
    const rows = summary
      .map(
        (s) => `<tr><td>${esc(s.name)}</td><td>${s.start.toLocaleString()}</td><td>${s.killed.toLocaleString()}</td><td>${s.wounded.toLocaleString()}</td><td>${s.captured.toLocaleString()}</td><td>${Math.round(s.share * 100)}%</td></tr>`,
      )
      .join("");
    const end = $("end");
    end.innerHTML = `<div class="panel">
      <h2 class="${winner === viewer ? "good" : winner === null ? "" : "bad"}">${title}</h2>
      <p>${esc(why)}</p>
      <table><thead><tr><th></th><th>Men</th><th>Killed</th><th>Wounded</th><th>Captured</th><th>Still fighting</th></tr></thead><tbody>${rows}</tbody></table>
      <div class="actions"><button id="again">Fight again</button><button id="menu" class="secondary">Main menu</button><button id="stay" class="secondary">Look at the field</button></div>
    </div>`;
    end.hidden = false;
    $("again").addEventListener("click", () => {
      const url = new URL(location.href);
      url.searchParams.set("seed", String(Math.floor(Math.random() * 1e9)));
      location.href = url.toString();
    });
    $("menu").addEventListener("click", () => (location.href = "./"));
    $("stay").addEventListener("click", () => (end.hidden = true));
  }
}
