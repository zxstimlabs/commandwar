// Messages between the UI thread and the simulation worker.
import type { BattleDef } from "./battles";
import type { BattleInfo } from "./generated/BattleInfo";
import type { Command } from "./generated/Command";
import type { Event } from "./generated/Event";
import type { Phase } from "./generated/Phase";

export interface SideSummary {
  name: string;
  men: number;
  start: number;
  killed: number;
  wounded: number;
  captured: number;
  /** Share of starting men still in fighting units. */
  share: number;
}

export type ToWorker =
  /** `packs`: the bundled War Packs (see battles.ts). An unknown `scenario` loads the first battle. */
  | { type: "init"; packs: string; scenario: string; seed: number; viewer: number; ai: number[] }
  /** Start publishing frames once the renderer can consume them. */
  | { type: "start" }
  | { type: "command"; command: Command }
  /** Battle seconds per real second; 0 pauses. */
  | { type: "speed"; ticksPerSecond: number };

/** A sector identified by the general’s contact number, never an attack target. */
export interface Estimate {
  x: number; y: number; rx: number; ry: number;
  side: number;
  tag: string;
  stale: boolean;
  contact: number;
  from: number;
  source: string;
  arrived: number;
  blocks: [number, number];
  /** Observation age in seconds, including any time before deployment. */
  age: number;
  report?: number;
}

export interface Frame {
  estimates?: Estimate[];
  type: "frame";
  tick: number;
  tickFraction: number;
  phase: Phase;
  /** The viewer's own blocks, in `BattleInfo.units` order. */
  units: Float32Array;
  /** The viewer's enemy contacts. */
  contacts: Float32Array;
  /** Friendly unit ID, visible contact ID, kind (melee, friendly charge, enemy charge). */
  engagements: Uint32Array;
  /** General's last reports, one row per entry in BattleInfo.leaders. */
  leaders: Float32Array;
  couriers: Float32Array;
  generals: Float32Array;
  events: Event[];
  summary: SideSummary[];
  /** Present when the fog of war was recomputed. */
  fog?: Uint8Array;
}

export type FromWorker =
  | { type: "ready"; def: BattleDef; info: BattleInfo; unitFields: string[]; leaderFields: string[]; contactFields: string[]; courierFields: string[] }
  | Frame
  | { type: "drillSent"; command: Extract<Command, {type: "Drill"}> }
  | { type: "rejected"; command: Command; reason: string }
  | { type: "error"; message: string };

/** Index of each named field in a flat per-row buffer. */
export function fieldIndex<K extends string>(fields: string[], names: readonly K[]): Record<K, number> {
  const out = {} as Record<K, number>;
  for (const n of names) {
    const i = fields.indexOf(n);
    if (i < 0) throw new Error(`simulation does not export field "${n}"`);
    out[n] = i;
  }
  return out;
}
