// Every battle the game offers. The menu lists them in this order and the battle
// page loads them by id. Names, armies and maps come from the data files, so a
// new scenario only needs a line here.
import napoleonic from "../../data/eras/napoleonic.ron?raw";
import roman from "../../data/eras/roman.ron?raw";
import theBrook from "../../data/scenarios/the_brook.ron?raw";
import theRidge from "../../data/scenarios/the_ridge.ron?raw";
import type { MapStyle } from "./menu/theatre-map";

export interface BattleDef {
  /** Used in the battle page's URL. */
  id: string;
  /** Era rules, as RON text. */
  era: string;
  /** Map and armies, as RON text. */
  scenario: string;
  /** How the menu draws its map: in the style of the era. */
  map: MapStyle;
  /** A test battle that is not balanced yet. */
  experimental?: boolean;
}

export const BATTLES: BattleDef[] = [
  { id: "the_brook", era: roman, scenario: theBrook, map: "papyrus" },
  { id: "the_ridge", era: napoleonic, scenario: theRidge, map: "paper", experimental: true },
];

/** The battle with this id, or the first one. */
export function findBattle(id: string | null): BattleDef {
  return BATTLES.find((b) => b.id === id) ?? BATTLES[0];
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
