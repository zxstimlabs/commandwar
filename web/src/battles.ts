// Every battle the game offers comes from the War Packs in packs/, bundled here
// as text. The menu lists their scenarios (`listBattles` in the simulation) and
// the battle page loads one by its id. A new battle is a new pack: no code.
import type { MapStyle } from "./menu/theatre-map";

const files = import.meta.glob("../../packs/**/*.ron", { query: "?raw", import: "default", eager: true }) as Record<
  string,
  string
>;

/** Every pack file keyed by its path inside packs/, as JSON for the simulation. */
export const PACKS: string = JSON.stringify(
  Object.fromEntries(Object.entries(files).map(([path, text]) => [path.replace(/^.*\/packs\//, ""), text])),
);

export type MarkerShape = "box" | "round" | "wedge" | "chevron";

/** Pre-battle testimony and a sector in geographic map coordinates. */
export type CouncilReport = {
  title: string;
  scene: number;
  brief: string;
  detail: string;
} & (
  | { intel: number; area: { rx: number; ry: number } }
  | { intel?: undefined; source: string; area: { x: number; y: number; rx: number; ry: number } }
);

/** Table textures, presentation and engraved symbols supplied by a pack. */
export interface TableArt {
  fog?: {
    deployment: "briefing" | "observed";
    labels: Record<string, string>;
    stale_after: number;
  };
  drill_tags?: Record<string, string>;
  desks?: { planning?: string; battle?: string; weight?: "crescent"; trim?: string; battle_flame?: boolean }[];
  manual_deployment?: boolean;
  north_at_bottom?: boolean[];
  council?: { file: string; reports: CouncilReport[][] };
  assets_from?: string;
  vegetation?: Record<string, "trees" | "brush">;
  compact?: { label: string; width: number; keep_tags: string[] };
  signal_icons?: Record<string, string>;
  planning: string;
  battle: string;
  map: string;
  materials?: ("ivory" | "walnut")[];
  markers?: {
    shock_tags?: string[];
    troops?: Record<string, MarkerShape>;
    forms?: Record<string, MarkerShape>;
    suffixes?: string[];
  };
  ink?: { guard: string[]; advance: string; attack: string };
  hands?: { general: string; advisor: string };
  miniatures?: {
    file: string;
    mirror_sides?: number[];
    troops: Record<string, { rect: [number, number, number, number]; height: number }>;
  };
  portraits?: {
    file: string;
    generals: number[];
    unknown: number;
    troops: Record<string, number>;
    names: Record<string, string>;
    leaders: number[][];
  };
  camp?: {
    lamp: string;
    lamp_placement?: {
      edge?: "top" | "bottom";
      x: number;
      offset_y: number;
      beside?: boolean;
      width: number;
      wick_right: boolean;
      angle?: number;
    };
    compass: { x: number; y: number };
    battle_wick: { x: number; y: number };
  };
  spot_heights?: { x: number; y: number }[];
  commanders: string[];
  briefings: string[];
  layouts: string[];
  emblems: Record<string, string>;
}

export interface BattleDef {
  /** The scenario's id, used in the battle page's URL. */
  id: string;
  /** The War Pack that holds it. */
  pack: string;
  /** A test battle that is not balanced yet. */
  experimental: boolean;
  /** The pack's art section: how front-ends present it. */
  art: { menu_map?: MapStyle; table?: TableArt } | null;
}

/** How the menu draws a battle's map: in the style of its era. */
export function menuMap(def: BattleDef): MapStyle {
  return def.art?.menu_map ?? "paper";
}

export interface BattleOptions {
  id: string;
  /** The side the player commands. */
  side?: number;
  /** AI commands both sides. */
  spectate?: boolean;
  /** Fixes the battle's randomness, so the same orders replay the same battle. */
  seed?: number;
}

/** Link to the battle page, relative to the site root. */
export function battleUrl({ id, side, spectate, seed }: BattleOptions): string {
  const params = new URLSearchParams({ scenario: id });
  if (spectate) params.set("spectate", "1");
  else if (side) params.set("side", String(side));
  if (seed !== undefined) params.set("seed", String(seed));
  return `battle?${params}`;
}
