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

/** Table textures, presentation and engraved symbols supplied by a pack. */
export interface TableArt {
  planning: string;
  battle: string;
  map: string;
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
