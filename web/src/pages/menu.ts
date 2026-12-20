// The start menu, laid over a detailed map of a whole region drawn in the style
// of the chosen battle's era. Panels open by address (#battle, #watch, #how,
// #about), so the browser's back button closes them.
import "../theme.css";
import "../menu.css";
import { BATTLES, type BattleDef, battleUrl } from "../battles";
import type { BattleInfo } from "../generated/BattleInfo";
import { drawTheatre } from "../menu/theatre-map";
import init, { Battle } from "../wasm-pkg/cw_wasm.js";

interface Entry {
  def: BattleDef;
  info: BattleInfo;
}

const PANELS = ["battle", "watch", "how", "about"] as const;
type Panel = (typeof PANELS)[number];

const $ = (id: string) => document.getElementById(id)!;
const esc = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const canvas = $("warmap") as HTMLCanvasElement;
const panelEl = $("panel");

let entries: Entry[] = [];
let selected = 0;
let side = 0;

/** Reads every battle's name and armies through the simulation itself. */
async function load(): Promise<Entry[]> {
  await init();
  return BATTLES.map((def) => {
    const battle = new Battle(def.era, def.scenario, 1, 0, Uint8Array.from([0, 1]));
    try {
      return { def, info: JSON.parse(battle.info()) as BattleInfo };
    } finally {
      battle.free();
    }
  });
}

function currentPanel(): Panel | null {
  const h = location.hash.slice(1);
  return (PANELS as readonly string[]).includes(h) ? (h as Panel) : null;
}

// --- The map ------------------------------------------------------------------

let drawn = "";
function drawMap() {
  const e = entries[selected];
  if (!e) return;
  const dpr = Math.min(devicePixelRatio || 1, 2);
  const key = [e.def.map, innerWidth, innerHeight, dpr].join();
  if (key === drawn) return;
  drawn = key;
  canvas.width = Math.round(innerWidth * dpr);
  canvas.height = Math.round(innerHeight * dpr);
  drawTheatre(canvas, e.def.map);
}

/** Changes the map with a short fade, when a battle of another era is chosen. */
let fade = 0;
function showMap() {
  clearTimeout(fade);
  canvas.classList.add("out");
  fade = window.setTimeout(() => {
    drawMap();
    canvas.classList.remove("out");
  }, 160);
}

// --- Panels -------------------------------------------------------------------

function armyCard(e: Entry, k: number, choosable: boolean): string {
  const s = e.info.sides[k];
  const units = e.info.units.filter((u) => u.side === k);
  const men = units.reduce((a, u) => a + u.start_men, 0);
  const counts = new Map<string, number>();
  for (const u of units) counts.set(u.type_name, (counts.get(u.type_name) ?? 0) + 1);
  const list = [...counts]
    .map(([type, c]) => `<span>${esc(type)}${c > 1 ? ` <span class="dim">×${c}</span>` : ""}</span>`)
    .join("");
  const chosen = choosable && k === side;
  const body = `<span class="head"><span class="swatch"></span><b>${esc(s.name)}</b></span>
    <span class="count">${men.toLocaleString()} men · ${units.length} units</span>
    <span class="units">${list}</span>`;
  if (!choosable) return `<div class="army" style="--side:${esc(s.color)}">${body}</div>`;
  return `<button class="army${chosen ? " chosen" : ""}" data-side="${k}" aria-pressed="${chosen}" style="--side:${esc(s.color)}">
    ${body}<span class="you">${chosen ? "Your command" : "Command this army"}</span></button>`;
}

function battlePanel(watch: boolean): string {
  const e = entries[selected];
  const list = entries
    .map(
      (x, i) => `<button class="scenario${i === selected ? " chosen" : ""}" data-i="${i}" aria-pressed="${i === selected}">
        <span class="name">${esc(x.info.name)}</span><span class="era">${esc(x.info.era)}</span>
        ${x.def.experimental ? '<span class="tag">Experimental</span>' : ""}</button>`,
    )
    .join("");
  return `<h2>${watch ? "Watch a battle" : "New battle"}</h2>
    <p class="lede">${watch ? "Two AI generals fight it out. You see the field as the first army sees it." : "Choose a battlefield and the army you will command."}</p>
    <div class="scenarios">${list}</div>
    <p class="brief">${esc(e.info.description)}</p>
    ${e.def.experimental ? '<p class="note">A test battle. Its balance is unfinished.</p>' : ""}
    <div class="armies">${e.info.sides.map((_, k) => armyCard(e, k, !watch)).join("")}</div>
    <details class="more">
      <summary>Battle seed</summary>
      <label>Seed <input id="seed" inputmode="numeric" pattern="[0-9]*" placeholder="Random" autocomplete="off" /></label>
      <p>The same seed and the same orders replay the same battle.</p>
    </details>
    <div class="actions">
      <button id="go" class="primary go">${watch ? "Watch the battle" : "To battle"}</button>
      <span class="hint"><kbd>Enter</kbd></span>
    </div>`;
}

const HOW = `<h2>How to play</h2>
  <p class="lede">You are the general. You give the orders; your officers and men carry them out, if the orders reach them in time.</p>
  <h3>Deployment</h3>
  <p>Before the battle, place your units anywhere in your deployment zone, turn them to face the enemy and give opening orders. Choose where your general stands.</p>
  <h3>Orders ride by messenger</h3>
  <p>Once battle starts, every order rides out from your general and arrives after a delay. Keep your general close behind the line, but out of reach of the enemy.</p>
  <h3>You see what your army sees</h3>
  <p>Hills, ridges, woods and villages block sight. An enemy behind a crest or in dead ground stays hidden until someone can see it.</p>
  <h3>Morale decides battles</h3>
  <p>Losses, charges, attacks on the flank or rear and nearby routs shake units: Steady, Shaken, Wavering, then Routing. An army quits the field when too few of its men are still fighting.</p>
  <h3>Controls</h3>
  <dl class="keys">
    <dt>Select</dt><dd>Click a unit · Shift-click to add · Shift-drag a box</dd>
    <dt>Move or attack</dt><dd>Right-click the ground or a visible enemy</dd>
    <dt>Hold</dt><dd>H</dd>
    <dt>General</dt><dd>Click the general's flag (or G), then right-click</dd>
    <dt>Deployment</dt><dd>Drag units · Q and E to turn · Enter to begin</dd>
    <dt>Camera</dt><dd>Drag the map · WASD or arrow keys · wheel to zoom · F to fit</dd>
    <dt>Time</dt><dd>Space to pause · 1 to 4 for speed</dd>
  </dl>`;

const ABOUT = `<h2>About</h2>
  <p class="lede">CommandWar is a real-time battle game across the eras of history, played as the general.</p>
  <p>It is an early prototype. The first era is the Roman Republic; more eras, battles and a campaign will follow.</p>
  <p>Two engines drive every battle: <b>WarComputer</b> works out casualties, odds and morale, and <b>WarBrain</b> is the AI general, who sees and orders only what a human general could.</p>
  <p>The game is open source. The code is under the GNU AGPL 3.0 or later, and the eras and scenarios under CC BY-SA 4.0. Contributions are welcome.</p>
  <p><a href="https://github.com/zxstimlabs/commandwar" target="_blank" rel="noopener">Source code and contributing on GitHub</a></p>
  <p class="fine">© 2026 Pyhash LLC and the CommandWar contributors. CommandWar is a trademark of Pyhash LLC.</p>`;

function renderPanel() {
  const panel = currentPanel();
  for (const a of document.querySelectorAll<HTMLAnchorElement>("#nav a")) {
    if (a.dataset.panel === panel) a.setAttribute("aria-current", "page");
    else a.removeAttribute("aria-current");
  }
  panelEl.hidden = panel === null;
  if (panel === "battle" || panel === "watch") panelEl.innerHTML = battlePanel(panel === "watch");
  else if (panel === "how") panelEl.innerHTML = HOW;
  else if (panel === "about") panelEl.innerHTML = ABOUT;
  else panelEl.innerHTML = "";
}

function go() {
  const panel = currentPanel();
  if (panel !== "battle" && panel !== "watch") return;
  const raw = (document.getElementById("seed") as HTMLInputElement | null)?.value.trim() ?? "";
  const seed = /^\d+$/.test(raw) ? Number(raw) >>> 0 : undefined;
  const watch = panel === "watch";
  location.href = battleUrl({ id: entries[selected].def.id, side, spectate: watch, seed });
}

panelEl.addEventListener("click", (ev) => {
  const t = (ev.target as HTMLElement).closest<HTMLElement>("button");
  if (!t) return;
  if (t.dataset.i !== undefined) {
    const i = Number(t.dataset.i);
    if (i !== selected) {
      const era = entries[selected].def.map;
      selected = i;
      side = 0;
      renderPanel();
      if (entries[i].def.map !== era) showMap();
    }
  } else if (t.dataset.side !== undefined) {
    side = Number(t.dataset.side);
    renderPanel();
  } else if (t.id === "go") {
    go();
  }
});

document.addEventListener("keydown", (ev) => {
  const tag = (ev.target as HTMLElement).tagName;
  if (ev.key === "Escape" && currentPanel()) {
    history.replaceState(null, "", location.pathname + location.search);
    renderPanel();
  } else if (ev.key === "Enter" && (tag === "BODY" || tag === "INPUT")) {
    go();
  }
});

addEventListener("hashchange", renderPanel);
let resizing = 0;
addEventListener("resize", () => {
  clearTimeout(resizing);
  resizing = window.setTimeout(drawMap, 150);
});

load()
  .then((loaded) => {
    entries = loaded;
    renderPanel();
    drawMap();
    document.body.classList.add("ready");
  })
  .catch((err) => {
    $("status").textContent = `Could not load the battles: ${(err as Error).message ?? err}`;
  });
