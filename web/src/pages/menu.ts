// Menu panels are addressable by hash so browser navigation works.
import { type BattleDef, battleUrl, menuMap, PACKS } from "../battles";
import type { BattleInfo } from "../generated/BattleInfo";
import { initTheatre } from "../menu/theatre-map";
import init, { Battle, listBattles } from "../wasm-pkg/cw_wasm.js";

interface Entry {
  def: BattleDef;
  info: BattleInfo;
}

const PANELS = ["battle", "watch", "how", "about"] as const;
type Panel = (typeof PANELS)[number];

const $ = (id: string) => document.getElementById(id)!;
const esc = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const setPanelMap = initTheatre();
const panelEl = $("panel");

let entries: Entry[] = [];
let selected = 0;
let side = 0;

/** Reads every battle's name and armies through the simulation itself. */
async function load(): Promise<Entry[]> {
  await init();
  const defs = JSON.parse(listBattles(PACKS)) as BattleDef[];
  defs.sort((a, b) => Number(!!b.art?.table) - Number(!!a.art?.table));
  return defs.map((def) => {
    const battle = new Battle(PACKS, def.id, 1, 0, Uint8Array.from([0, 1]));
    try {
      // The engine only supplies a viewer's own roster. Read each starting
      // army separately for the side picker, never during a running battle.
      const info = JSON.parse(battle.info()) as BattleInfo;
      for (const side of info.sides.slice(1)) {
        const other = new Battle(PACKS, def.id, 1, side.id, new Uint8Array());
        try {
          info.units.push(...(JSON.parse(other.info()) as BattleInfo).units);
        } finally {
          other.free();
        }
      }
      return { def, info };
    } finally {
      battle.free();
    }
  });
}

function currentPanel(): Panel | null {
  const h = location.hash.slice(1);
  return (PANELS as readonly string[]).includes(h) ? (h as Panel) : null;
}

const fullscreen = $("fullscreen");
if (document.fullscreenEnabled) {
  fullscreen.hidden = false;
  fullscreen.title = "Enter fullscreen";
  fullscreen.onclick = () => {
    if (document.fullscreenElement) void document.exitFullscreen();
    else void document.documentElement.requestFullscreen();
  };
  document.addEventListener("fullscreenchange", () => {
    fullscreen.title = document.fullscreenElement ? "Exit fullscreen" : "Enter fullscreen";
    fullscreen.setAttribute("aria-label", fullscreen.title);
  });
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
  // Mirror the map logo’s opposing armies without relying on color.
  const arrow = k === 0
    ? '<path d="M1 8h16v3H1zM15 3l10 6.5L15 16z"/>'
    : '<path fill="none" stroke="currentColor" stroke-width="2.5" d="M10 3 3 9.5 10 16M4 9.5h8m3 0h4m3 0h4"/>';
  const body = `<span class="head"><svg viewBox="0 0 26 18" fill="currentColor" aria-hidden="true">${arrow}</svg><b>${esc(s.name)}</b></span>
    ${e.def.art?.table ? `<span>${esc(e.def.art.table.commanders[k])}</span>` : ""}
    <span class="count">${men.toLocaleString()} men · ${units.length} units</span>
    <span class="units">${list}</span>`;
  if (!choosable) return `<div class="army">${body}</div>`;
  return `<button class="army${chosen ? " chosen" : ""}" data-side="${k}" aria-pressed="${chosen}">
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
    <dt>War table</dt><dd>Right-drag a line to deploy · P to draw a plan or write a note</dd>
    <dt>Camera</dt><dd>Middle-drag · WASD or arrow keys · wheel to zoom · F to fit</dd>
    <dt>Time</dt><dd>Space to pause or resume · 1 Slow (½×) · 2 Normal (real time) · 3 Fast (4×) · 4 Very fast (20×) · 5 Super fast (120×)</dd>
  </dl>`;

const ABOUT = `<h2>About</h2>
  <p class="lede">CommandWar is a real-time battle game across the eras of history, played as the general.</p>
  <p>It is an early prototype. The first era is the Roman Republic; more eras, battles and a campaign will follow.</p>
  <p><b>WarSim</b> moves the armies and carries reports. <b>WarComputer</b> works out casualties, odds and morale, and <b>WarBrain</b> is the AI general, who sees and orders only what a human general could.</p>
  <p>The game is open source. The code is under the GNU AGPL 3.0 or later, and the eras and scenarios under CC BY-SA 4.0. Contributions are welcome.</p>
  <p><a href="https://github.com/zxstimlabs/commandwar" target="_blank" rel="noopener">Source code and contributing on GitHub</a></p>
  <p class="fine">© 2026 Pyhash LLC and the CommandWar contributors. CommandWar is a trademark of Pyhash LLC.</p>`;

function renderPanel() {
  const panel = currentPanel();
  const opening = panelEl.hidden && panel !== null;
  document.body.classList.toggle("in-panel", panel !== null);
  panelEl.hidden = panel === null;
  const setup = panel === "battle" || panel === "watch";
  setPanelMap(panel !== null, setup ? menuMap(entries[selected].def) : undefined);
  const content = $("content");
  if (setup) content.innerHTML = battlePanel(panel === "watch");
  else if (panel === "how") content.innerHTML = HOW;
  else if (panel === "about") content.innerHTML = ABOUT;
  else content.innerHTML = "";
  if (opening) {
    panelEl.scrollTop = 0;
    $("back").focus();
  }
}

function go() {
  const panel = currentPanel();
  if (!entries.length) return;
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
      selected = i;
      side = 0;
      renderPanel();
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

load()
  .then((loaded) => {
    entries = loaded;
    renderPanel();
    addEventListener("hashchange", renderPanel);
    document.body.classList.add("ready");
  })
  .catch((err) => {
    $("status").textContent = `Could not load the battles: ${(err as Error).message ?? err}`;
  });
