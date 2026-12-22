// Paints the battlefield once: ground cover, hillshading and contour lines, like a
// staff officer's map. Rendering only; the simulation has its own copy of the map.
import type { MapInfo } from "../generated/MapInfo";

/** Bilinear elevation lookup over the grid-corner heights the sim exported. */
export class Heights {
  private readonly stride: number;
  constructor(private readonly map: MapInfo) {
    this.stride = map.cols + 1;
  }

  at(x: number, y: number): number {
    const m = this.map;
    const gx = Math.min(Math.max(x / m.cell, 0), m.cols);
    const gy = Math.min(Math.max(y / m.cell, 0), m.rows);
    const i = Math.min(Math.floor(gx), m.cols - 1);
    const j = Math.min(Math.floor(gy), m.rows - 1);
    const tx = gx - i;
    const ty = gy - j;
    const h = m.heights;
    const s = this.stride;
    const top = h[j * s + i] + (h[j * s + i + 1] - h[j * s + i]) * tx;
    const bottom = h[(j + 1) * s + i] + (h[(j + 1) * s + i + 1] - h[(j + 1) * s + i]) * tx;
    return top + (bottom - top) * ty;
  }
}

function terrainIndex(map: MapInfo, x: number, y: number): number {
  const i = Math.min(Math.max(Math.floor(x / map.cell), 0), map.cols - 1);
  const j = Math.min(Math.max(Math.floor(y / map.cell), 0), map.rows - 1);
  return map.terrain[j * map.cols + i];
}

/** The War Packs' key for the ground at a point, such as "woods". */
export function terrainAt(map: MapInfo, x: number, y: number): string {
  return map.terrain_kinds[terrainIndex(map, x, y)];
}

/** What players read for the ground at a point. */
export function terrainName(map: MapInfo, x: number, y: number): string {
  return map.terrain_names[terrainIndex(map, x, y)];
}

type Rgb = [number, number, number];

// Ground colours by terrain key. Kinds a pack adds without art here are drawn as
// open ground.
const GROUND: Record<string, Rgb> = {
  open: [222, 221, 190],
  woods: [150, 168, 118],
  town: [205, 190, 168],
  marsh: [184, 205, 192],
};
const HIGH: Rgb = [214, 196, 150];

/** Deterministic per-pixel noise for stippling. */
export function hash(x: number, y: number): number {
  let h = (x * 374761393 + y * 668265263) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

/** Metres per canvas pixel. */
export const TERRAIN_MPP = 2.5;

export function paintTerrain(map: MapInfo, heights: Heights): HTMLCanvasElement {
  const W = Math.ceil(map.width / TERRAIN_MPP);
  const H = Math.ceil(map.height / TERRAIN_MPP);
  const canvas = document.createElement("canvas");
  canvas.width = W;
  canvas.height = H;
  const ctx = canvas.getContext("2d")!;
  const img = ctx.createImageData(W, H);

  let lo = Infinity;
  let hi = -Infinity;
  for (const h of map.heights) {
    lo = Math.min(lo, h);
    hi = Math.max(hi, h);
  }
  const span = Math.max(hi - lo, 1);
  // Light from the north-west, as on most maps.
  const L = [-0.55, -0.55, 0.63];

  for (let py = 0; py < H; py++) {
    for (let px = 0; px < W; px++) {
      const x = (px + 0.5) * TERRAIN_MPP;
      const y = (py + 0.5) * TERRAIN_MPP;
      const h = heights.at(x, y);
      const gx = (heights.at(x + TERRAIN_MPP, y) - heights.at(x - TERRAIN_MPP, y)) / (2 * TERRAIN_MPP);
      const gy = (heights.at(x, y + TERRAIN_MPP) - heights.at(x, y - TERRAIN_MPP)) / (2 * TERRAIN_MPP);
      const k = 3; // exaggerate relief so gentle slopes still read
      const nx = -gx * k;
      const ny = -gy * k;
      const nz = 1;
      const len = Math.hypot(nx, ny, nz);
      const light = (nx * L[0] + ny * L[1] + nz * L[2]) / len;
      const shade = Math.min(1.12, Math.max(0.72, 0.92 + 0.5 * (light - 0.63)));

      const kind = terrainAt(map, x, y);
      const base = GROUND[kind] ?? GROUND.open;
      const t = kind === "open" || !(kind in GROUND) ? Math.max(0, (h - lo) / span) * 0.85 : 0;
      let r = base[0] + (HIGH[0] - base[0]) * t;
      let g = base[1] + (HIGH[1] - base[1]) * t;
      let b = base[2] + (HIGH[2] - base[2]) * t;

      const n = hash(px, py);
      if (kind === "woods" && n < 0.09) {
        r *= 0.72;
        g *= 0.78;
        b *= 0.7;
      } else if (kind === "marsh" && py % 6 === 0 && (px + Math.floor(py / 6) * 3) % 9 < 4) {
        r *= 0.8;
        g *= 0.88;
        b *= 0.95;
      }
      const o = (py * W + px) * 4;
      img.data[o] = Math.min(255, r * shade);
      img.data[o + 1] = Math.min(255, g * shade);
      img.data[o + 2] = Math.min(255, b * shade);
      img.data[o + 3] = 255;
    }
  }
  ctx.putImageData(img, 0, 0);

  drawTowns(ctx, map);
  drawContours(ctx, heights, map, lo, hi);
  drawGrid(ctx, map);
  return canvas;
}

function drawTowns(ctx: CanvasRenderingContext2D, map: MapInfo) {
  ctx.fillStyle = "rgba(110, 84, 70, 0.75)";
  for (let j = 0; j < map.rows; j++) {
    for (let i = 0; i < map.cols; i++) {
      if (map.terrain_kinds[map.terrain[j * map.cols + i]] !== "town") continue;
      for (let b = 0; b < 3; b++) {
        const x = (i * map.cell + 6 + hash(i, j * 7 + b) * (map.cell - 22)) / TERRAIN_MPP;
        const y = (j * map.cell + 6 + hash(j, i * 5 + b) * (map.cell - 22)) / TERRAIN_MPP;
        const w = (8 + hash(i + b, j) * 10) / TERRAIN_MPP;
        const h = (8 + hash(j + b, i) * 10) / TERRAIN_MPP;
        ctx.fillRect(x, y, w, h);
      }
    }
  }
}

/** Marching squares over a fine sample of the heightmap. */
export function drawContours(
  ctx: CanvasRenderingContext2D, heights: Heights, map: MapInfo, lo: number, hi: number,
  { interval = 5, offset = 0, indexInterval = 25 } = {},
) {
  const step = 12.5;
  const cols = Math.ceil(map.width / step);
  const rows = Math.ceil(map.height / step);
  const grid = new Float32Array((cols + 1) * (rows + 1));
  for (let j = 0; j <= rows; j++) {
    for (let i = 0; i <= cols; i++) grid[j * (cols + 1) + i] = heights.at(i * step, j * step);
  }
  const at = (i: number, j: number) => grid[j * (cols + 1) + i];
  for (let level = Math.ceil((lo - offset) / interval) * interval + offset; level <= hi; level += interval) {
    const major = level % indexInterval === 0;
    ctx.strokeStyle = major ? "rgba(120, 88, 50, 0.55)" : "rgba(120, 88, 50, 0.28)";
    ctx.lineWidth = major ? 1.4 : 0.8;
    ctx.beginPath();
    for (let j = 0; j < rows; j++) {
      for (let i = 0; i < cols; i++) {
        const c = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
        const pts: [number, number][] = [];
        const edges: [number, number, number, number][] = [
          [0, 1, i, j],
          [1, 2, i + 1, j],
          [3, 2, i, j + 1],
          [0, 3, i, j],
        ];
        for (const [a, b] of edges) {
          if ((c[a] < level) === (c[b] < level)) continue;
          const t = (level - c[a]) / (c[b] - c[a]);
          const [ax, ay] = corner(a, i, j);
          const [bx, by] = corner(b, i, j);
          pts.push([(ax + (bx - ax) * t) * step, (ay + (by - ay) * t) * step]);
        }
        for (let p = 0; p + 1 < pts.length; p += 2) {
          ctx.moveTo(pts[p][0] / TERRAIN_MPP, pts[p][1] / TERRAIN_MPP);
          ctx.lineTo(pts[p + 1][0] / TERRAIN_MPP, pts[p + 1][1] / TERRAIN_MPP);
        }
      }
    }
    ctx.stroke();
  }
}

function corner(k: number, i: number, j: number): [number, number] {
  return k === 0 ? [i, j] : k === 1 ? [i + 1, j] : k === 2 ? [i + 1, j + 1] : [i, j + 1];
}

/** Faint 500 m grid for judging distance. */
function drawGrid(ctx: CanvasRenderingContext2D, map: MapInfo) {
  ctx.strokeStyle = "rgba(60, 60, 60, 0.12)";
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (let x = 500; x < map.width; x += 500) {
    ctx.moveTo(x / TERRAIN_MPP, 0);
    ctx.lineTo(x / TERRAIN_MPP, map.height / TERRAIN_MPP);
  }
  for (let y = 500; y < map.height; y += 500) {
    ctx.moveTo(0, y / TERRAIN_MPP);
    ctx.lineTo(map.width / TERRAIN_MPP, y / TERRAIN_MPP);
  }
  ctx.stroke();
}

/** Upscaling factor of the fog canvas over the map grid. */
export const FOG_SCALE = 4;

/** Fog of war: one cell per map cell, upscaled and blurred into soft edges. */
export class FogCanvas {
  readonly canvas: HTMLCanvasElement;
  private readonly ctx: CanvasRenderingContext2D;
  private readonly cells: HTMLCanvasElement;
  private readonly cellCtx: CanvasRenderingContext2D;
  private readonly img: ImageData;

  constructor(private readonly map: MapInfo) {
    this.cells = document.createElement("canvas");
    this.cells.width = map.cols;
    this.cells.height = map.rows;
    this.cellCtx = this.cells.getContext("2d")!;
    this.img = this.cellCtx.createImageData(map.cols, map.rows);
    this.canvas = document.createElement("canvas");
    this.canvas.width = map.cols * FOG_SCALE;
    this.canvas.height = map.rows * FOG_SCALE;
    this.ctx = this.canvas.getContext("2d")!;
  }

  update(visible: Uint8Array | null) {
    const d = this.img.data;
    for (let k = 0; k < this.map.cols * this.map.rows; k++) {
      const hidden = visible ? visible[k] === 0 : false;
      d[k * 4] = 34;
      d[k * 4 + 1] = 40;
      d[k * 4 + 2] = 58;
      d[k * 4 + 3] = hidden ? 92 : 0;
    }
    this.cellCtx.putImageData(this.img, 0, 0);
    const { width, height } = this.canvas;
    this.ctx.clearRect(0, 0, width, height);
    this.ctx.imageSmoothingEnabled = true;
    this.ctx.filter = `blur(${FOG_SCALE * 0.6}px)`;
    this.ctx.drawImage(this.cells, 0, 0, width, height);
    this.ctx.filter = "none";
  }
}
