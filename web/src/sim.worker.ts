// Runs the Rust simulation (compiled to WASM) off the UI thread, so the map never
// stutters however busy the battle or the AI gets.
import init, { Battle, listBattles } from "./wasm-pkg/cw_wasm.js";
import type { BattleDef } from "./battles";
import type { Event } from "./generated/Event";
import type { Phase } from "./generated/Phase";
import type { FromWorker, ToWorker } from "./protocol";
import { reconnaissance } from "./recon";
import { turnTable } from "./orientation";
import { FRAME_MS } from "./playback";

const FOG_EVERY_MS = 400;
const MAX_TICKS_PER_FRAME = 40;

let recon: ReturnType<typeof reconnaissance>;
let turn: ReturnType<typeof turnTable> | undefined;
let battle: Battle | null = null;
let ticksPerSecond = 0;
let carry = 0;
let last = performance.now();
let lastFog = 0;
let fogDirty = true;
let pending: Event[] = [];

const post = (msg: FromWorker) => {
  const transfer: Transferable[] = [];
  if (msg.type === "frame") {
    turn?.frame(msg);
    recon?.project(msg);
    transfer.push(msg.units.buffer, msg.leaders.buffer, msg.contacts.buffer, msg.couriers.buffer,
      msg.engagements.buffer, msg.generals.buffer);
    if (msg.fog) transfer.push(msg.fog.buffer);
  }
  (self as unknown as Worker).postMessage(msg, transfer);
};

function frame() {
  if (!battle) return;
  const now = performance.now();
  const dt = (now - last) / 1000;
  last = now;
  const phase = JSON.parse(battle.phase()) as Phase;

  let events: Event[] = pending;
  pending = [];
  if (phase.phase === "Deployment") {
    // No time passes, but the AI deploys and declares itself ready.
    events = events.concat(JSON.parse(battle.step(1)) as Event[]);
  } else if (phase.phase === "Battle" && ticksPerSecond > 0) {
    carry += dt * ticksPerSecond;
    const ticks = Math.min(Math.floor(carry), MAX_TICKS_PER_FRAME);
    carry -= ticks;
    if (carry > MAX_TICKS_PER_FRAME) carry = 0; // fell behind: drop the backlog
    if (ticks > 0) events = events.concat(JSON.parse(battle.step(ticks)) as Event[]);
  }
  if (events.some((e) => e.type === "BattleStarted" || e.type === "BattleEnded" || e.type === "UnitLost")) {
    fogDirty = true;
  }

  const units = new Float32Array(battle.units());
  const leaders = new Float32Array(battle.leaders());
  const contacts = new Float32Array(battle.contacts());
  const couriers = new Float32Array(battle.couriers());
  const engagements = battle.engagements();
  const generals = new Float32Array(battle.generals());
  let fog: Uint8Array | undefined;
  if (fogDirty || now - lastFog > FOG_EVERY_MS) {
    fog = new Uint8Array(battle.fog());
    lastFog = now;
    fogDirty = false;
  }
  post(
    {
      type: "frame",
      tick: battle.tick(),
      tickFraction: carry % 1,
      phase: JSON.parse(battle.phase()) as Phase,
      units,
      leaders,
      contacts,
      engagements,
      couriers,
      generals,
      events,
      summary: JSON.parse(battle.summary()),
      fog,
    },
  );
}

self.onmessage = async (e: MessageEvent<ToWorker>) => {
  const msg = e.data;
  try {
    switch (msg.type) {
      case "init": {
        await init();
        const defs = JSON.parse(listBattles(msg.packs)) as BattleDef[];
        const def = defs.find((entry) => entry.id === msg.scenario) ?? defs[0];
        battle = new Battle(msg.packs, def.id, msg.seed, msg.viewer, Uint8Array.from(msg.ai));
        const ready: FromWorker = {
          type: "ready",
          def,
          info: JSON.parse(battle.info()),
          leaderFields: Battle.leaderFields(),
          unitFields: Battle.unitFields(),
          contactFields: Battle.contactFields(),
          courierFields: Battle.courierFields(),
        };
        turn = def.art?.table?.north_at_bottom?.[msg.viewer] ? turnTable(ready) : undefined;
        recon = reconnaissance(ready, msg.viewer);
        post(ready);
        break;
      }
      case "start": {
        last = performance.now();
        frame();
        setInterval(frame, FRAME_MS);
        break;
      }
      case "command": {
        if (!battle) return;
        if (msg.command.type === "Order" && msg.command.order.kind === "Attack" && recon &&
            !recon.canAttack(msg.command.order.target)) {
          post({ type: "rejected", command: msg.command, reason: "Target unconfirmed. Choose an identified formation or screen the sector." });
          break;
        }
        try {
          const events = JSON.parse(battle.command(JSON.stringify(turn?.command(msg.command) ?? msg.command))) as Event[];
          pending = pending.concat(events);
          if (msg.command.type === "Drill" && !events.some(e => e.type === "OrderNotSent")) {
            post({ type: "drillSent", command: msg.command });
          }
          if (msg.command.type !== "Order") fogDirty = true;
        } catch (err) {
          post({ type: "rejected", command: msg.command, reason: String((err as Error).message ?? err) });
        }
        break;
      }
      case "speed":
        ticksPerSecond = Math.max(0, msg.ticksPerSecond);
        // Keep progress through the current second when pausing or switching
        // speed. Never bill the elapsed time at a newly selected higher rate.
        last = performance.now();
        break;
    }
  } catch (err) {
    post({ type: "error", message: String((err as Error).message ?? err) });
  }
};
