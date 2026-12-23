import { Container, NineSliceSprite, Sprite, Texture } from "pixi.js";
import type { BattleDef, TableArt } from "../battles";

const assets = import.meta.glob<string>("../../../packs/*/art/*.{jpg,png,webp}", {
  query: "?url", import: "default", eager: true,
});

export interface Table {
  northAtBottom: boolean;
  desk?: NonNullable<TableArt["desks"]>[number];
  paper: HTMLImageElement;
  planning: HTMLImageElement;
  battle: Promise<HTMLImageElement | undefined>;
  art: TableArt;
  hands?: { general: string; advisor: string };
  lamp?: HTMLImageElement;
  miniatures?: HTMLImageElement;
}

/** Only a pack with a complete table replaces the procedural map. */
export async function prepareTable(def: BattleDef, viewer: number): Promise<Table | undefined> {
  const base = def.art?.table;
  if (!base) return;
  const desk = base.desks?.[viewer];
  const art = { ...base, planning: desk?.planning ?? base.planning, battle: desk?.battle ?? base.battle };
  const asset = (file: string) => assets[`../../../packs/${def.pack}/art/${file}`]
    ?? assets[`../../../packs/${art.assets_from}/art/${file}`];
  const [paper, planning, battle, lamp] = [art.map, art.planning, art.battle, ...(art.camp ? [art.camp.lamp] : [])].map((file) => {
    const img = new Image();
    if (file === art.battle) img.fetchPriority = "low";
    img.src = asset(file) ?? "";
    return img;
  });
  const optional = async (file?: string) => {
    if (!file || !asset(file)) return;
    const img = new Image();
    img.src = asset(file);
    return img.decode().then(() => img).catch(() => {
      console.warn("Could not load", file, "for", def.pack);
      return undefined;
    });
  };
  const minis = optional(art.miniatures?.file);
  try {
    await Promise.all([paper.decode(), planning.decode(), minis]);
  } catch {
    console.warn("Could not load the table for", def.pack);
    return;
  }

  const el = (id: string) => document.getElementById(id)!;
  const app = el("app");
  app.classList.add("table");
  app.classList.toggle("camp", !!art.camp);
  // Preparation is playable while the second table finishes loading.
  const battleSurface = battle.decode().then(() => battle).catch(() => {
    console.warn("Could not load the battle background for", def.pack);
    return undefined;
  });
  if (art.portraits && asset(art.portraits.file)) {
    app.classList.add("rts");
    if (desk?.trim) app.style.setProperty("--trim", desk.trim);
    if (art.council && asset(art.council.file)) {
      app.style.setProperty("--scenes", `url("${asset(art.council.file)}")`);
    }
    app.style.setProperty("--timber", `url("${asset(art.planning)}")`);
    app.style.setProperty("--portraits", `url("${asset(art.portraits.file)}")`);
  }
  el("planning").hidden = false;
  el("original").textContent = art.layouts[viewer] ?? "Reset layout";
  el("compact").hidden = !art.compact;
  if (art.compact) el("compact").textContent = art.compact.label;
  const title = document.createElement("h2");
  title.textContent = art.commanders[viewer];
  const orders = document.createElement("p");
  orders.textContent = art.briefings[viewer];
  el("briefing").before(title);
  el("briefing").after(orders);
  el("side").append(el("log"));
  const hands = art.hands && { general: asset(art.hands.general), advisor: asset(art.hands.advisor) };
  return { desk, northAtBottom: !!art.north_at_bottom?.[viewer], paper, planning, battle: battleSurface, art, hands, lamp, miniatures: await minis };
}

/** Two cast bronze weights straddle opposite edges of the sheet. */
export function paperweights(width: number, height: number, ornament?: "crescent") {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 256;
  const ctx = canvas.getContext("2d")!;
  ctx.translate(128, 128);
  const bronze = ctx.createLinearGradient(-65, -66, 65, 66);
  ["#fff0b3", "#bc7833", "#5d3013", "#b47133", "#442110"].forEach((c, i) => bronze.addColorStop(i / 4, c));
  const disc = (r: number, fill: string | CanvasGradient, y = 0) => {
    ctx.beginPath();
    ctx.arc(0, y, r, 0, Math.PI * 2);
    ctx.fillStyle = fill;
    ctx.fill();
  };
  ctx.shadowColor = "#1c0a00e0";
  ctx.shadowBlur = 18;
  ctx.shadowOffsetX = 9;
  ctx.shadowOffsetY = 14;
  disc(85, "#301505", 8);
  ctx.shadowColor = "transparent";
  disc(85, bronze);
  disc(77, "#4c280f");
  disc(72, bronze);
  if (ornament === "crescent") {
    disc(66, "#0d4145");
    disc(47, bronze, 5);
    disc(47, "#0d4145", -16);
    disc(20, bronze, -16);
  } else {
    disc(66, "#462410");
    for (let i = 0; i < 12; i++) {
      ctx.rotate(Math.PI / 6);
      ctx.beginPath();
      ctx.ellipse(0, 37, 8, 23, 0, 0, Math.PI * 2);
      ctx.fillStyle = i > 3 && i < 9 ? "#d09449" : "#996032";
      ctx.fill();
    }
    disc(25, "#3b1e0a");
    disc(22, bronze);
  }
  const texture = Texture.from(canvas);
  texture.source.autoGenerateMipmaps = true;
  const pair: Sprite[] = [];
  for (const [x, y] of [[14, 12], [width - 14, height - 12]]) {
    const weight = new Sprite(texture);
    weight.anchor.set(.5);
    weight.position.set(x, y);
    weight.setSize(136);
    pair.push(weight);
  }
  return pair;
}

/** Both desks live under the parchment, in the same world coordinates.
 * Only a viewport resize can change the layout. Keep the corners at their
 * natural proportions by extending the centre of the wood for wide/tall views. */
export class TableSurface extends Container {
  private readonly planning: NineSliceSprite;
  private battle?: NineSliceSprite;
  private readonly reduced = matchMedia("(prefers-reduced-motion: reduce)");
  private transitionStart?: number;
  private spanX = 0;
  private spanY = 0;
  minZoom = 0;
  get battleLight() { return this.battle?.alpha ?? 0; }

  /** Convert a point in the unstretched top-right corner to map coordinates. */
  fromTopRight(x: number, y: number) {
    const scale = (this.battle ?? this.planning).scale.x;
    return {
      x: this.x + this.spanX / 2 - x * scale,
      y: this.y - this.spanY / 2 + y * scale,
      scale,
    };
  }

  constructor(private readonly table: Table, private readonly map: { width: number; height: number }) {
    super();
    this.position.set(map.width / 2, map.height / 2);
    this.planning = this.surface(table.planning);
    void table.battle.then((image) => {
      if (!image || this.destroyed) return;
      this.battle = this.surface(image);
      this.battle.alpha = 0;
      this.layout(this.battle);
    });
  }

  private surface(image: HTMLImageElement) {
    const x = image.naturalWidth * .22;
    const y = image.naturalHeight * .24;
    return this.addChild(new NineSliceSprite({
      texture: Texture.from(image), anchor: .5,
      leftWidth: x, rightWidth: x, topHeight: y, bottomHeight: y,
    }));
  }

  private layout(sprite: NineSliceSprite) {
    const scale = Math.min(this.spanX / sprite.texture.width, this.spanY / sprite.texture.height);
    sprite.scale.set(scale);
    sprite.setSize(this.spanX / scale, this.spanY / scale);
  }

  resize(width: number, height: number, fit: number, top: number) {
    // Edge ornaments are close to the sides of a fitted, illustrated desk.
    // If the lamp sits above the map, the parchment can be off centre.
    const offset = Math.abs(top + this.map.height * fit / 2 - height / 2);
    this.minZoom = this.table.desk?.planning ? Math.min(.95, height / (height + 2 * offset)) * fit
      : .79 * Math.min(width / this.map.width, height / this.map.height);
    this.spanX = width / this.minZoom;
    this.spanY = height / this.minZoom;
    this.layout(this.planning);
    if (this.battle) this.layout(this.battle);
  }

  showBattle() {
    if (!this.battle || !this.planning.visible) return;
    const now = performance.now();
    this.transitionStart ??= now;
    this.battle.alpha = this.reduced.matches ? 1 : Math.min(1, (now - this.transitionStart) / 900);
    this.planning.visible = this.battle.alpha < 1;
  }
}
