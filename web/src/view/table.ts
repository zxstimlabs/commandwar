import type { BattleDef, TableArt } from "../battles";

const assets = import.meta.glob<string>("../../../packs/*/art/*.{jpg,png,webp}", {
  query: "?url", import: "default", eager: true,
});

export interface Table {
  paper: HTMLImageElement;
  art: TableArt;
}

/** Only a pack with a complete table replaces the procedural map. */
export async function prepareTable(def: BattleDef, viewer: number): Promise<Table | undefined> {
  const art = def.art?.table;
  if (!art) return;
  const images = [art.map, art.planning, art.battle].map((file) => {
    const img = new Image();
    img.src = assets[`../../../packs/${def.pack}/art/${file}`] ?? "";
    return img;
  });
  try {
    await Promise.all(images.map((img) => img.decode()));
  } catch {
    console.warn("Could not load the table for", def.pack);
    return;
  }

  const [paper, planning, battle] = images;
  const el = (id: string) => document.getElementById(id)!;
  const app = el("app");
  app.classList.add("table");
  app.style.setProperty("--planning", `url("${planning.src}")`);
  app.style.setProperty("--battle", `url("${battle.src}")`);
  el("planning").hidden = false;
  el("original").textContent = art.layouts[viewer];
  const title = document.createElement("h2");
  title.textContent = art.commanders[viewer];
  const orders = document.createElement("p");
  orders.textContent = art.briefings[viewer];
  el("briefing").before(title);
  el("briefing").after(orders);
  el("side").append(el("log"));
  return { paper, art };
}
