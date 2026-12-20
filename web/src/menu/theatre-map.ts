// The start menu's backdrop: a detailed map of a whole region, drawn in the style
// of an era (painted on papyrus for Rome, an engraved paper map for Napoleon).
// The land is generated from a seed: relief, a coast, rivers that flow downhill,
// lakes, mountain ranges, hills, forests, towns with their fields, and the roads
// between them. It is the same map every time for the same era.

export type MapStyle = "papyrus" | "paper";

type Rgb = [number, number, number];

interface Look {
  seed: number;
  /** Direction the sea lies in, from the middle of the map. */
  seaDir: [number, number];
  /** Share of the map under the sea. */
  seaShare: number;
  sea: Rgb;
  seaDeep: Rgb;
  low: Rgb;
  mid: Rgb;
  high: Rgb;
  peak: Rgb;
  ink: Rgb;
  water: Rgb;
  forest: Rgb;
  forestDark: Rgb;
  fields: Rgb[];
  roof: Rgb;
  road: Rgb;
  /** Writing material laid over the map. */
  sheet: Rgb;
  edge: Rgb;
  fibres: boolean;
  /** Engraved look: graticule, rhumb lines from the compass rose, foxing. */
  engraved: boolean;
}

const LOOKS: Record<MapStyle, Look> = {
  papyrus: {
    seed: 31,
    seaDir: [0.75, 0.66],
    seaShare: 0.3,
    sea: [156, 170, 146],
    seaDeep: [104, 128, 120],
    low: [176, 174, 124],
    mid: [196, 182, 136],
    high: [178, 154, 116],
    peak: [160, 146, 126],
    ink: [62, 42, 24],
    water: [84, 112, 108],
    forest: [104, 116, 62],
    forestDark: [62, 74, 38],
    fields: [
      [200, 176, 100],
      [174, 166, 94],
      [156, 146, 84],
      [210, 188, 124],
    ],
    roof: [158, 78, 50],
    road: [118, 82, 48],
    sheet: [232, 208, 156],
    edge: [128, 88, 46],
    fibres: true,
    engraved: false,
  },
  paper: {
    seed: 77,
    seaDir: [0.8, -0.6],
    seaShare: 0.2,
    sea: [176, 198, 204],
    seaDeep: [128, 158, 176],
    low: [204, 208, 172],
    mid: [214, 202, 164],
    high: [190, 172, 140],
    peak: [172, 164, 154],
    ink: [40, 36, 34],
    water: [92, 128, 156],
    forest: [124, 146, 100],
    forestDark: [80, 102, 70],
    fields: [
      [216, 204, 154],
      [198, 198, 144],
      [188, 180, 134],
      [224, 214, 176],
    ],
    roof: [132, 66, 54],
    road: [104, 78, 56],
    sheet: [240, 233, 214],
    edge: [176, 152, 112],
    fibres: false,
    engraved: true,
  },
};

// World size in map units; the screen shows it scaled to cover.
const COLS = 480;
const ROWS = 270;
const CELL = 4;
const WW = COLS * CELL;
const WH = ROWS * CELL;

// --- Noise and randomness ----------------------------------------------------

function hash(x: number, y: number): number {
  let h = (x * 374761393 + y * 668265263) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

function noise(x: number, y: number): number {
  const i = Math.floor(x);
  const j = Math.floor(y);
  const u = x - i;
  const v = y - j;
  const su = u * u * (3 - 2 * u);
  const sv = v * v * (3 - 2 * v);
  const a = hash(i, j);
  const b = hash(i + 1, j);
  const c = hash(i, j + 1);
  const d = hash(i + 1, j + 1);
  return a + (b - a) * su + (c - a) * sv + (a - b - c + d) * su * sv;
}

/** Fractal noise; each octave turned so the lattice does not line up. */
function fbm(x: number, y: number, octaves: number): number {
  let sum = 0;
  let amp = 0.5;
  let total = 0;
  for (let o = 0; o < octaves; o++) {
    const a = o * 0.7;
    const c = Math.cos(a);
    const s = Math.sin(a);
    sum += amp * noise(x * c - y * s + o * 17.3, x * s + y * c + o * 9.1);
    total += amp;
    x *= 2.03;
    y *= 2.03;
    amp *= 0.5;
  }
  return sum / total;
}

function random(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t ^= t + Math.imul(t ^ (t >>> 7), 61 | t);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const clamp = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), hi);
const smooth = (a: number, b: number, v: number) => {
  const t = clamp((v - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};
const mix = (a: Rgb, b: Rgb, t: number): Rgb => [
  a[0] + (b[0] - a[0]) * t,
  a[1] + (b[1] - a[1]) * t,
  a[2] + (b[2] - a[2]) * t,
];
const rgba = ([r, g, b]: Rgb, a: number) => `rgba(${r | 0}, ${g | 0}, ${b | 0}, ${a})`;

/** Min-heap of cell indices keyed by a float. */
class Heap {
  private keys: number[] = [];
  private vals: number[] = [];
  get size() {
    return this.vals.length;
  }
  push(key: number, val: number) {
    const k = this.keys;
    const v = this.vals;
    let i = v.length;
    k.push(key);
    v.push(val);
    while (i > 0) {
      const p = (i - 1) >> 1;
      if (k[p] <= key) break;
      k[i] = k[p];
      v[i] = v[p];
      i = p;
    }
    k[i] = key;
    v[i] = val;
  }
  pop(): number {
    const k = this.keys;
    const v = this.vals;
    const top = v[0];
    const lastK = k.pop()!;
    const lastV = v.pop()!;
    const n = v.length;
    if (n > 0) {
      let i = 0;
      for (;;) {
        const l = 2 * i + 1;
        if (l >= n) break;
        const r = l + 1;
        const c = r < n && k[r] < k[l] ? r : l;
        if (k[c] >= lastK) break;
        k[i] = k[c];
        v[i] = v[c];
        i = c;
      }
      k[i] = lastK;
      v[i] = lastV;
    }
    return top;
  }
}

const N8 = [
  [1, 0],
  [-1, 0],
  [0, 1],
  [0, -1],
  [1, 1],
  [-1, -1],
  [1, -1],
  [-1, 1],
];

// --- The generated world -------------------------------------------------------

interface World {
  look: Look;
  /** Height at cell centres, 0..1 over the map; below `sea` is water. */
  h: Float32Array;
  sea: number;
  /** 1 open sea, 2 lake, 0 land. */
  water: Uint8Array;
  /** Distance from land in cells, for sea cells (smoothed). */
  shore: Float32Array;
  acc: Float32Array;
  forest: Uint8Array;
  rivers: { pts: number[]; acc: number[] }[];
  towns: { x: number; y: number; big: boolean }[];
  roads: number[][];
  rose: { x: number; y: number; r: number } | null;
}

const idx = (i: number, j: number) => j * COLS + i;
const inside = (i: number, j: number) => i >= 0 && j >= 0 && i < COLS && j < ROWS;

function generate(look: Look): World {
  const seed = look.seed;
  const rnd = random(seed);
  const ox = seed * 13.37;
  const oy = seed * 7.91;

  // Relief: warped fractal noise, ridged mountain ranges, falling toward the sea.
  const h = new Float32Array(COLS * ROWS);
  for (let j = 0; j < ROWS; j++) {
    for (let i = 0; i < COLS; i++) {
      const px = (i * CELL) / 300 + ox;
      const py = (j * CELL) / 300 + oy;
      const qx = fbm(px + 1.7, py + 9.2, 4);
      const qy = fbm(px + 8.3, py + 2.8, 4);
      let v = fbm(px + 2.6 * qx, py + 2.6 * qy, 6);
      const range = smooth(0.5, 0.72, fbm(px * 0.45 + 40, py * 0.45 + 40, 3));
      let ridge = 0;
      let amp = 0.55;
      let f = 1.3;
      for (let o = 0; o < 4; o++) {
        const r = 1 - Math.abs(2 * noise(px * f + 21 + o * 5, py * f + 7 - o * 3) - 1);
        ridge += amp * r * r;
        amp *= 0.5;
        f *= 2.1;
      }
      v = v * 0.85 + range * ridge * 0.42;
      const nx = i / COLS - 0.5;
      const ny = j / ROWS - 0.5;
      v -= (nx * look.seaDir[0] + ny * look.seaDir[1]) * 0.75;
      h[idx(i, j)] = v;
    }
  }
  let lo = Infinity;
  let hi = -Infinity;
  for (const v of h) {
    lo = Math.min(lo, v);
    hi = Math.max(hi, v);
  }
  for (let k = 0; k < h.length; k++) h[k] = (h[k] - lo) / (hi - lo);
  blur(h, 1);
  const sorted = Float32Array.from(h).sort();
  const sea = sorted[Math.floor(sorted.length * look.seaShare)];

  // Open sea is water below sea level that reaches the edge; the rest are lakes.
  const water = new Uint8Array(COLS * ROWS);
  const stack: number[] = [];
  for (let i = 0; i < COLS; i++) stack.push(idx(i, 0), idx(i, ROWS - 1));
  for (let j = 0; j < ROWS; j++) stack.push(idx(0, j), idx(COLS - 1, j));
  while (stack.length) {
    const c = stack.pop()!;
    if (water[c] || h[c] >= sea) continue;
    water[c] = 1;
    const i = c % COLS;
    const j = (c / COLS) | 0;
    for (const [di, dj] of N8.slice(0, 4)) if (inside(i + di, j + dj)) stack.push(idx(i + di, j + dj));
  }

  // Rivers: fill hollows from the sea inward (priority flood), so every land cell
  // drains somewhere; filled hollows deep enough become lakes.
  const down = new Int32Array(COLS * ROWS).fill(-1);
  const filled = Float32Array.from(h);
  const seen = new Uint8Array(COLS * ROWS);
  const order: number[] = [];
  const heap = new Heap();
  for (let j = 0; j < ROWS; j++) {
    for (let i = 0; i < COLS; i++) {
      const c = idx(i, j);
      if (water[c] === 1 || i === 0 || j === 0 || i === COLS - 1 || j === ROWS - 1) {
        seen[c] = 1;
        heap.push(filled[c], c);
      }
    }
  }
  while (heap.size) {
    const c = heap.pop();
    order.push(c);
    const i = c % COLS;
    const j = (c / COLS) | 0;
    for (const [di, dj] of N8) {
      const ni = i + di;
      const nj = j + dj;
      if (!inside(ni, nj)) continue;
      const n = idx(ni, nj);
      if (seen[n]) continue;
      seen[n] = 1;
      filled[n] = Math.max(h[n], filled[c] + 1e-6);
      down[n] = c;
      heap.push(filled[n], n);
    }
  }
  for (let c = 0; c < h.length; c++) if (!water[c] && filled[c] - h[c] > 0.024) water[c] = 2;
  // Drop small ponds: keep lakes of 90 cells or more.
  const lakeSeen = new Uint8Array(COLS * ROWS);
  for (let c0 = 0; c0 < h.length; c0++) {
    if (water[c0] !== 2 || lakeSeen[c0]) continue;
    const cells: number[] = [];
    const todo = [c0];
    lakeSeen[c0] = 1;
    while (todo.length) {
      const c = todo.pop()!;
      cells.push(c);
      const i = c % COLS;
      const j = (c / COLS) | 0;
      for (const [di, dj] of N8.slice(0, 4)) {
        if (!inside(i + di, j + dj)) continue;
        const n = idx(i + di, j + dj);
        if (water[n] === 2 && !lakeSeen[n]) {
          lakeSeen[n] = 1;
          todo.push(n);
        }
      }
    }
    if (cells.length < 90) for (const c of cells) water[c] = 0;
  }

  const acc = new Float32Array(COLS * ROWS);
  for (let c = 0; c < acc.length; c++) {
    const i = c % COLS;
    const j = (c / COLS) | 0;
    acc[c] = water[c] === 1 ? 0 : 0.6 + fbm(i / 40 + 90, j / 40 + 90, 2);
  }
  for (let k = order.length - 1; k >= 0; k--) {
    const c = order[k];
    if (down[c] >= 0 && water[c] !== 1) acc[down[c]] += acc[c];
  }

  const RIVER = 220;
  const isRiver = (c: number) => water[c] !== 1 && acc[c] >= RIVER;
  const feeds = new Uint8Array(COLS * ROWS);
  for (let c = 0; c < acc.length; c++) if (isRiver(c) && down[c] >= 0) feeds[down[c]] = 1;
  const drawn = new Uint8Array(COLS * ROWS);
  const sources: number[] = [];
  for (let c = 0; c < acc.length; c++) if (isRiver(c) && !feeds[c]) sources.push(c);
  sources.sort((a, b) => acc[b] - acc[a]);
  const rivers: World["rivers"] = [];
  const wiggle = (x: number, y: number): [number, number] => [
    x + (noise(x / 23 + 400, y / 23) - 0.5) * CELL * 1.6,
    y + (noise(x / 23, y / 23 + 400) - 0.5) * CELL * 1.6,
  ];
  for (const s of sources) {
    let pts: number[] = [];
    let accs: number[] = [];
    const flush = () => {
      if (pts.length >= 6) rivers.push(chaikin(pts, accs, 3));
      pts = [];
      accs = [];
    };
    let c = s;
    for (;;) {
      const i = c % COLS;
      const j = (c / COLS) | 0;
      if (water[c] === 2) {
        flush();
      } else {
        const [x, y] = water[c] === 1 || drawn[c] ? [(i + 0.5) * CELL, (j + 0.5) * CELL] : wiggle((i + 0.5) * CELL, (j + 0.5) * CELL);
        pts.push(x, y);
        accs.push(acc[c]);
      }
      if (drawn[c] || water[c] === 1 || down[c] < 0) break;
      drawn[c] = 1;
      c = down[c];
    }
    flush();
  }

  // How far each sea cell is from land, for the water-lining along the coast.
  const shore = new Float32Array(COLS * ROWS).fill(1e9);
  const queue: number[] = [];
  for (let c = 0; c < shore.length; c++) {
    if (water[c] !== 1) {
      shore[c] = 0;
      queue.push(c);
    }
  }
  for (let q = 0; q < queue.length; q++) {
    const c = queue[q];
    const i = c % COLS;
    const j = (c / COLS) | 0;
    for (const [di, dj] of N8) {
      const ni = i + di;
      const nj = j + dj;
      if (!inside(ni, nj)) continue;
      const n = idx(ni, nj);
      const d = shore[c] + (di && dj ? 1.414 : 1);
      if (d < shore[n]) {
        shore[n] = d;
        queue.push(n);
      }
    }
  }
  blur(shore, 2);

  // Towns: on low ground by rivers and the coast, spread apart.
  const near = (c: number, r: number, test: (n: number) => boolean) => {
    const i = c % COLS;
    const j = (c / COLS) | 0;
    for (let dj = -r; dj <= r; dj++)
      for (let di = -r; di <= r; di++) if (inside(i + di, j + dj) && test(idx(i + di, j + dj))) return true;
    return false;
  };
  const elev = (c: number) => (h[c] - sea) / (1 - sea);
  const candidates: { c: number; score: number }[] = [];
  for (let j = 8; j < ROWS - 8; j += 3) {
    for (let i = 8; i < COLS - 8; i += 3) {
      const c = idx(i, j);
      if (water[c] || elev(c) > 0.3) continue;
      const river = near(c, 2, (n) => isRiver(n));
      const coast = near(c, 3, (n) => water[n] === 1);
      if (!river && !coast) continue;
      candidates.push({ c, score: (river ? 1 : 0) + (coast ? 0.8 : 0) + (0.3 - elev(c)) + rnd() * 0.6 });
    }
  }
  candidates.sort((a, b) => b.score - a.score);
  const towns: World["towns"] = [];
  for (const { c, score } of candidates) {
    const x = ((c % COLS) + 0.5) * CELL;
    const y = (((c / COLS) | 0) + 0.5) * CELL;
    if (towns.some((t) => Math.hypot(t.x - x, t.y - y) < 170)) continue;
    towns.push({ x, y, big: score > 2.1 && towns.length < 5 });
    if (towns.length >= 16) break;
  }

  // Roads join the towns along easy ground (a spanning tree plus a few loops).
  const roads: number[][] = [];
  const linked = [0];
  const edges: [number, number][] = [];
  while (linked.length < towns.length) {
    let best: [number, number] | null = null;
    let bestD = Infinity;
    for (const a of linked) {
      for (let b = 0; b < towns.length; b++) {
        if (linked.includes(b)) continue;
        const d = Math.hypot(towns[a].x - towns[b].x, towns[a].y - towns[b].y);
        if (d < bestD) {
          bestD = d;
          best = [a, b];
        }
      }
    }
    if (!best) break;
    linked.push(best[1]);
    edges.push(best);
  }
  for (let a = 0; a < towns.length; a++) {
    for (let b = a + 1; b < towns.length; b++) {
      const d = Math.hypot(towns[a].x - towns[b].x, towns[a].y - towns[b].y);
      if (d < 260 && !edges.some(([p, q]) => (p === a && q === b) || (p === b && q === a)) && rnd() < 0.35) {
        edges.push([a, b]);
      }
    }
  }
  for (const [a, b] of edges) {
    const path = route(h, water, acc, sea, towns[a], towns[b]);
    if (path) roads.push(path);
  }

  // Forests: in damp patches below the mountains, cleared around towns.
  const forest = new Uint8Array(COLS * ROWS);
  for (let j = 0; j < ROWS; j++) {
    for (let i = 0; i < COLS; i++) {
      const c = idx(i, j);
      if (water[c] || isRiver(c)) continue;
      const e = elev(c);
      if (e < 0.03 || e > 0.62) continue;
      const damp = fbm(i / 34 + 300, j / 34 + 300, 4) + (acc[c] > 40 ? 0.04 : 0);
      if (damp < 0.53 + e * 0.12) continue;
      const x = (i + 0.5) * CELL;
      const y = (j + 0.5) * CELL;
      if (towns.some((t) => Math.hypot(t.x - x, t.y - y) < (t.big ? 75 : 55))) continue;
      forest[c] = 1;
    }
  }

  // A compass rose out at sea, where it has room.
  let rose: World["rose"] = null;
  let far = 0;
  for (let j = 30; j < ROWS - 30; j += 2) {
    for (let i = Math.floor(COLS * 0.5); i < COLS - 30; i += 2) {
      const c = idx(i, j);
      if (water[c] === 1 && shore[c] > far) {
        far = shore[c];
        rose = { x: (i + 0.5) * CELL, y: (j + 0.5) * CELL, r: 0 };
      }
    }
  }
  if (rose) rose.r = clamp(far * CELL * 0.7, 0, 70);
  if (rose && rose.r < 28) rose = null;

  return { look, h, sea, water, shore, acc, forest, rivers, towns, roads, rose };
}

/** Box blur in place, `passes` times. */
function blur(f: Float32Array, passes: number) {
  const tmp = new Float32Array(f.length);
  for (let p = 0; p < passes; p++) {
    for (let j = 0; j < ROWS; j++) {
      for (let i = 0; i < COLS; i++) {
        let s = 0;
        let n = 0;
        for (let dj = -1; dj <= 1; dj++)
          for (let di = -1; di <= 1; di++)
            if (inside(i + di, j + dj)) {
              s += f[idx(i + di, j + dj)];
              n++;
            }
        tmp[idx(i, j)] = s / n;
      }
    }
    f.set(tmp);
  }
}

/** Chaikin corner cutting, carrying a value along the line. */
function chaikin(pts: number[], vals: number[], iterations: number): { pts: number[]; acc: number[] } {
  let p = pts;
  let v = vals;
  for (let it = 0; it < iterations; it++) {
    const np: number[] = [p[0], p[1]];
    const nv: number[] = [v[0]];
    for (let k = 0; k + 1 < v.length; k++) {
      const [x0, y0, x1, y1] = [p[2 * k], p[2 * k + 1], p[2 * k + 2], p[2 * k + 3]];
      np.push(x0 * 0.75 + x1 * 0.25, y0 * 0.75 + y1 * 0.25, x0 * 0.25 + x1 * 0.75, y0 * 0.25 + y1 * 0.75);
      nv.push(v[k] * 0.75 + v[k + 1] * 0.25, v[k] * 0.25 + v[k + 1] * 0.75);
    }
    np.push(p[p.length - 2], p[p.length - 1]);
    nv.push(v[v.length - 1]);
    p = np;
    v = nv;
  }
  return { pts: p, acc: v };
}

/** Cheapest path for a road on a half-resolution grid: avoid slopes and water. */
function route(
  h: Float32Array,
  water: Uint8Array,
  acc: Float32Array,
  sea: number,
  a: { x: number; y: number },
  b: { x: number; y: number },
): number[] | null {
  const S = 2;
  const cols = COLS / S;
  const rows = ROWS / S;
  const at = (i: number, j: number) => idx(i * S, j * S);
  const start = Math.floor(a.y / CELL / S) * cols + Math.floor(a.x / CELL / S);
  const goal = Math.floor(b.y / CELL / S) * cols + Math.floor(b.x / CELL / S);
  const gx = goal % cols;
  const gy = (goal / cols) | 0;
  const cost = new Float32Array(cols * rows).fill(Infinity);
  const from = new Int32Array(cols * rows).fill(-1);
  const heap = new Heap();
  cost[start] = 0;
  heap.push(0, start);
  while (heap.size) {
    const c = heap.pop();
    if (c === goal) break;
    const i = c % cols;
    const j = (c / cols) | 0;
    for (const [di, dj] of N8) {
      const ni = i + di;
      const nj = j + dj;
      if (ni < 0 || nj < 0 || ni >= cols || nj >= rows) continue;
      const n = nj * cols + ni;
      const cell = at(ni, nj);
      if (water[cell]) continue;
      const step = di && dj ? 1.414 : 1;
      const climb = Math.abs(h[cell] - h[at(i, j)]) / (1 - sea);
      const ford = acc[cell] > 220 ? 4 : 0;
      const g = cost[c] + step * (1 + climb * 260) + ford;
      if (g < cost[n]) {
        cost[n] = g;
        from[n] = c;
        heap.push(g + Math.hypot(ni - gx, nj - gy), n);
      }
    }
  }
  if (from[goal] < 0) return null;
  const pts: number[] = [];
  for (let c = goal; c >= 0; c = from[c]) pts.push(((c % cols) + 0.5) * CELL * S, (((c / cols) | 0) + 0.5) * CELL * S);
  return chaikin(pts, new Array(pts.length / 2).fill(0), 2).pts;
}

// --- Drawing ----------------------------------------------------------------------

/** Marching squares over a cell-centred field: line segments in map units. */
function contour(f: Float32Array, level: number): number[] {
  const out: number[] = [];
  for (let j = 0; j + 1 < ROWS; j++) {
    for (let i = 0; i + 1 < COLS; i++) {
      const c = [f[idx(i, j)], f[idx(i + 1, j)], f[idx(i + 1, j + 1)], f[idx(i, j + 1)]];
      const corners = [
        [i, j],
        [i + 1, j],
        [i + 1, j + 1],
        [i, j + 1],
      ];
      const pts: number[] = [];
      for (const [a, b] of [
        [0, 1],
        [1, 2],
        [3, 2],
        [0, 3],
      ]) {
        if (c[a] < level === c[b] < level) continue;
        const t = (level - c[a]) / (c[b] - c[a]);
        pts.push(
          (corners[a][0] + (corners[b][0] - corners[a][0]) * t + 0.5) * CELL,
          (corners[a][1] + (corners[b][1] - corners[a][1]) * t + 0.5) * CELL,
        );
      }
      if (pts.length >= 4) out.push(pts[0], pts[1], pts[2], pts[3]);
      if (pts.length === 8) out.push(pts[4], pts[5], pts[6], pts[7]);
    }
  }
  return out;
}

function segments(ctx: CanvasRenderingContext2D, seg: number[]) {
  ctx.beginPath();
  for (let k = 0; k < seg.length; k += 4) {
    ctx.moveTo(seg[k], seg[k + 1]);
    ctx.lineTo(seg[k + 2], seg[k + 3]);
  }
  ctx.stroke();
}

/** Height at any point, by bilinear interpolation between cell centres. */
function heightAt(w: World, x: number, y: number): number {
  const gx = clamp(x / CELL - 0.5, 0, COLS - 1.001);
  const gy = clamp(y / CELL - 0.5, 0, ROWS - 1.001);
  const i = Math.floor(gx);
  const j = Math.floor(gy);
  const tx = gx - i;
  const ty = gy - j;
  const h = w.h;
  const a = h[idx(i, j)] + (h[idx(i + 1, j)] - h[idx(i, j)]) * tx;
  const b = h[idx(i, j + 1)] + (h[idx(i + 1, j + 1)] - h[idx(i, j + 1)]) * tx;
  return a + (b - a) * ty;
}

/** Paints the whole map at `q` canvas pixels per map unit. */
function paint(w: World, q: number): HTMLCanvasElement {
  const L = w.look;
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(WW * q);
  canvas.height = Math.round(WH * q);
  const ctx = canvas.getContext("2d")!;

  // Ground and sea, coloured by height and lit from the north-west, at twice
  // the cell resolution with fine detail added to the relief.
  const R = 2;
  const bw = COLS * R;
  const bh = ROWS * R;
  const hp = new Float32Array(bw * bh);
  for (let y = 0; y < bh; y++) {
    for (let x = 0; x < bw; x++) {
      const mx = ((x + 0.5) / R) * CELL;
      const my = ((y + 0.5) / R) * CELL;
      hp[y * bw + x] = heightAt(w, mx, my) + (fbm(mx / 9, my / 9, 3) - 0.5) * 0.012;
    }
  }
  const img = new ImageData(bw, bh);
  const span = 1 - w.sea;
  for (let y = 0; y < bh; y++) {
    for (let x = 0; x < bw; x++) {
      const c = idx(Math.min((x / R) | 0, COLS - 1), Math.min((y / R) | 0, ROWS - 1));
      const k = y * bw + x;
      const v = hp[k];
      let col: Rgb;
      const tone = 1 + (fbm(x / 18 + 50, y / 18 + 50, 3) - 0.5) * 0.08;
      if (w.water[c] === 1) {
        col = mix(L.sea, L.seaDeep, smooth(0, 26, w.shore[c]));
      } else if (w.water[c] === 2) {
        col = mix(L.sea, L.water, 0.25);
      } else {
        const e = (v - w.sea) / span;
        col =
          e < 0.22
            ? mix(L.low, L.mid, smooth(0, 0.22, e))
            : e < 0.5
              ? mix(L.mid, L.high, smooth(0.22, 0.5, e))
              : mix(L.high, L.peak, smooth(0.5, 0.85, e));
        const xl = Math.max(x - 1, 0);
        const xr = Math.min(x + 1, bw - 1);
        const yu = Math.max(y - 1, 0);
        const yd = Math.min(y + 1, bh - 1);
        const gx = (hp[y * bw + xr] - hp[y * bw + xl]) * 60;
        const gy = (hp[yd * bw + x] - hp[yu * bw + x]) * 60;
        const lit = clamp(1 - (gx + gy) * 0.5, 0.84, 1.12);
        col = [col[0] * lit, col[1] * lit, col[2] * lit];
      }
      img.data[k * 4] = clamp(col[0] * tone, 0, 255);
      img.data[k * 4 + 1] = clamp(col[1] * tone, 0, 255);
      img.data[k * 4 + 2] = clamp(col[2] * tone, 0, 255);
      img.data[k * 4 + 3] = 255;
    }
  }
  const base = document.createElement("canvas");
  base.width = bw;
  base.height = bh;
  base.getContext("2d")!.putImageData(img, 0, 0);
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(base, 0, 0, canvas.width, canvas.height);

  ctx.scale(q, q);
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  const rnd = random(L.seed + 1);
  const elev = (x: number, y: number) => (heightAt(w, x, y) - w.sea) / span;
  const cellAt = (x: number, y: number) => idx(clamp((x / CELL) | 0, 0, COLS - 1), clamp((y / CELL) | 0, 0, ROWS - 1));

  if (L.engraved) {
    // Graticule and rhumb lines from the compass rose.
    ctx.strokeStyle = rgba(L.ink, 0.1);
    ctx.lineWidth = 0.6;
    ctx.beginPath();
    for (let x = 160; x < WW; x += 160) {
      ctx.moveTo(x, 0);
      ctx.lineTo(x, WH);
    }
    for (let y = 120; y < WH; y += 160) {
      ctx.moveTo(0, y);
      ctx.lineTo(WW, y);
    }
    ctx.stroke();
    if (w.rose) {
      ctx.strokeStyle = rgba(L.ink, 0.14);
      ctx.beginPath();
      for (let k = 0; k < 16; k++) {
        const a = (k * Math.PI) / 8;
        ctx.moveTo(w.rose.x, w.rose.y);
        ctx.lineTo(w.rose.x + Math.cos(a) * 3000, w.rose.y + Math.sin(a) * 3000);
      }
      ctx.stroke();
    }
  }

  // Water-lining along the coast, then the coast itself and the lakes.
  const shoreLines = [1.4, 3, 5, 8, 12];
  shoreLines.forEach((d, n) => {
    ctx.strokeStyle = rgba(L.ink, 0.38 - n * 0.06);
    ctx.lineWidth = 0.7;
    segments(ctx, contour(w.shore, d));
  });
  const lakes = new Float32Array(COLS * ROWS);
  for (let c = 0; c < lakes.length; c++) lakes[c] = w.water[c] === 2 ? 1 : 0;
  blur(lakes, 1);
  ctx.strokeStyle = rgba(L.ink, 0.65);
  ctx.lineWidth = 0.9;
  segments(ctx, contour(lakes, 0.5));
  const land = new Float32Array(COLS * ROWS);
  for (let c = 0; c < land.length; c++) land[c] = w.water[c] === 1 ? 0 : 1;
  blur(land, 1);
  ctx.strokeStyle = rgba(L.ink, 0.85);
  ctx.lineWidth = 1.3;
  segments(ctx, contour(land, 0.5));

  // Fields around the towns: a patchwork of strips.
  for (const t of w.towns) {
    const rings = t.big ? 70 : 46;
    for (let f = 0; f < (t.big ? 70 : 38); f++) {
      const a = rnd() * Math.PI * 2;
      const r = 12 + Math.sqrt(rnd()) * rings;
      const x = t.x + Math.cos(a) * r;
      const y = t.y + Math.sin(a) * r;
      const c = cellAt(x, y);
      if (w.water[c] || elev(x, y) > 0.4) continue;
      const fw = 6 + rnd() * 9;
      const fh = 3 + rnd() * 5;
      ctx.save();
      ctx.translate(x, y);
      ctx.rotate(Math.floor(rnd() * 4) * (Math.PI / 4) + a * 0.2);
      ctx.fillStyle = rgba(L.fields[Math.floor(rnd() * L.fields.length)], 0.75);
      ctx.fillRect(-fw / 2, -fh / 2, fw, fh);
      ctx.strokeStyle = rgba(L.ink, 0.18);
      ctx.lineWidth = 0.4;
      ctx.strokeRect(-fw / 2, -fh / 2, fw, fh);
      ctx.restore();
    }
  }

  // Rivers: a dark bank line under the water colour, widening downstream.
  const widths = new Map<number, Path2D>();
  for (const r of w.rivers) {
    for (let k = 0; k + 1 < r.acc.length; k++) {
      const width = Math.round(Math.min(0.55 + Math.sqrt(r.acc[k]) / 16, 6) * 4) / 4;
      let p = widths.get(width);
      if (!p) widths.set(width, (p = new Path2D()));
      p.moveTo(r.pts[2 * k], r.pts[2 * k + 1]);
      p.lineTo(r.pts[2 * k + 2], r.pts[2 * k + 3]);
    }
  }
  for (const [width, p] of widths) {
    ctx.strokeStyle = rgba(L.ink, 0.55);
    ctx.lineWidth = width + 0.9;
    ctx.stroke(p);
  }
  for (const [width, p] of widths) {
    ctx.strokeStyle = rgba(L.water, 0.95);
    ctx.lineWidth = width;
    ctx.stroke(p);
  }

  // Roads, dashed.
  ctx.setLineDash([4, 2.5]);
  ctx.strokeStyle = rgba(L.road, 0.85);
  ctx.lineWidth = 1;
  for (const r of w.roads) {
    ctx.beginPath();
    ctx.moveTo(r[0], r[1]);
    for (let k = 2; k < r.length; k += 2) ctx.lineTo(r[k], r[k + 1]);
    ctx.stroke();
  }
  ctx.setLineDash([]);

  // Hills: small arcs on rising ground.
  const hills = new Path2D();
  for (let y = 6; y < WH; y += 11) {
    for (let x = 6; x < WW; x += 13) {
      const px = x + (rnd() - 0.5) * 8;
      const py = y + (rnd() - 0.5) * 6;
      const e = elev(px, py);
      if (w.water[cellAt(px, py)] || e < 0.36 || e > 0.55 || w.forest[cellAt(px, py)]) continue;
      if (noise(px / 30, py / 30) < 0.45) continue;
      const r = 3 + (e - 0.36) * 14;
      hills.moveTo(px - r, py);
      hills.quadraticCurveTo(px, py - r * 1.3, px + r, py);
    }
  }
  ctx.strokeStyle = rgba(L.ink, 0.45);
  ctx.lineWidth = 0.8;
  ctx.stroke(hills);

  // Forests: shadow, crown and a lit edge for each tree, drawn in three passes.
  const shadows = new Path2D();
  const crowns = new Path2D();
  const dark = new Path2D();
  const lights = new Path2D();
  for (let y = 2; y < WH; y += 4.2) {
    for (let x = 2; x < WW; x += 4.6) {
      const px = x + (rnd() - 0.5) * 3.4;
      const py = y + (rnd() - 0.5) * 3;
      if (!w.forest[cellAt(px, py)]) continue;
      const r = 1.9 + rnd() * 1.1;
      shadows.moveTo(px + 1.2 + r, py + 1.3);
      shadows.ellipse(px + 1.2, py + 1.3, r, r * 0.75, 0, 0, Math.PI * 2);
      const crown = rnd() < 0.35 ? dark : crowns;
      crown.moveTo(px + r, py);
      crown.arc(px, py, r, 0, Math.PI * 2);
      lights.moveTo(px - r * 0.2 + r * 0.45, py - r * 0.35);
      lights.arc(px - r * 0.2, py - r * 0.35, r * 0.45, 0, Math.PI * 2);
    }
  }
  ctx.fillStyle = rgba(L.ink, 0.25);
  ctx.fill(shadows);
  ctx.fillStyle = rgba(L.forest, 1);
  ctx.fill(crowns);
  ctx.fillStyle = rgba(L.forestDark, 1);
  ctx.fill(dark);
  ctx.strokeStyle = rgba(L.forestDark, 0.8);
  ctx.lineWidth = 0.35;
  ctx.stroke(crowns);
  ctx.fillStyle = "rgba(255, 250, 220, 0.22)";
  ctx.fill(lights);

  // Mountains: peaks lit on the west, shaded on the east, back to front.
  const peaks: { x: number; y: number; e: number }[] = [];
  for (let y = 6; y < WH; y += 13) {
    for (let x = 6; x < WW; x += 15) {
      const px = x + (rnd() - 0.5) * 10;
      const py = y + (rnd() - 0.5) * 8;
      const e = elev(px, py);
      if (!w.water[cellAt(px, py)] && e > 0.58 + noise(px / 25, py / 25) * 0.08) peaks.push({ x: px, y: py, e });
    }
  }
  peaks.sort((a, b) => a.y - b.y);
  for (const p of peaks) {
    const wdt = 12 + (p.e - 0.58) * 40 + rnd() * 4;
    const hgt = wdt * (0.7 + rnd() * 0.25);
    const tx = p.x + (rnd() - 0.5) * wdt * 0.25;
    const ty = p.y - hgt;
    const lx = p.x - wdt / 2;
    const rx = p.x + wdt / 2;
    const mid = p.x + wdt * (0.05 + rnd() * 0.12);
    ctx.beginPath();
    ctx.moveTo(lx, p.y);
    ctx.lineTo(tx, ty);
    ctx.lineTo(mid, p.y);
    ctx.closePath();
    ctx.fillStyle = rgba(mix(L.peak, [255, 250, 235], 0.35), 1);
    ctx.fill();
    ctx.beginPath();
    ctx.moveTo(tx, ty);
    ctx.lineTo(rx, p.y);
    ctx.lineTo(mid, p.y);
    ctx.closePath();
    ctx.fillStyle = rgba(mix(L.peak, L.ink, 0.35), 1);
    ctx.fill();
    if (p.e > 0.8) {
      ctx.beginPath();
      ctx.moveTo(tx, ty);
      ctx.lineTo(tx - wdt * 0.13, ty + hgt * 0.24);
      ctx.lineTo(tx + wdt * 0.03, ty + hgt * 0.18);
      ctx.lineTo(tx + wdt * 0.16, ty + hgt * 0.26);
      ctx.closePath();
      ctx.fillStyle = "rgba(252, 250, 244, 0.95)";
      ctx.fill();
    }
    ctx.strokeStyle = rgba(L.ink, 0.75);
    ctx.lineWidth = 0.6;
    ctx.beginPath();
    ctx.moveTo(lx, p.y);
    ctx.lineTo(tx, ty);
    ctx.lineTo(rx, p.y);
    ctx.stroke();
    ctx.lineWidth = 0.4;
    ctx.beginPath();
    for (let s = 1; s <= 3; s++) {
      const f = s / 4;
      ctx.moveTo(tx + (rx - tx) * f, ty + (p.y - ty) * f);
      ctx.lineTo(mid + (rx - mid) * f * 0.6, p.y);
    }
    ctx.stroke();
  }

  // Towns: roofs inside a wall for the larger ones.
  for (const t of w.towns) {
    const n = t.big ? 46 : 14;
    const spread = t.big ? 13 : 7;
    if (t.big) {
      ctx.strokeStyle = rgba(L.ink, 0.85);
      ctx.lineWidth = 1.1;
      ctx.beginPath();
      ctx.arc(t.x, t.y, spread + 3, 0, Math.PI * 2);
      ctx.stroke();
      ctx.fillStyle = rgba(L.ink, 0.9);
      for (let k = 0; k < 8; k++) {
        const a = (k * Math.PI) / 4;
        ctx.fillRect(t.x + Math.cos(a) * (spread + 3) - 1.1, t.y + Math.sin(a) * (spread + 3) - 1.1, 2.2, 2.2);
      }
    }
    for (let k = 0; k < n; k++) {
      const a = rnd() * Math.PI * 2;
      const r = Math.sqrt(rnd()) * spread;
      const bx = t.x + Math.cos(a) * r;
      const by = t.y + Math.sin(a) * r;
      const bw2 = 2 + rnd() * 2;
      const bh2 = 1.6 + rnd() * 1.4;
      ctx.fillStyle = rgba(L.ink, 0.6);
      ctx.fillRect(bx - bw2 / 2 + 0.4, by - bh2 / 2 + 0.4, bw2, bh2);
      ctx.fillStyle = rgba(mix(L.roof, [255, 255, 255], rnd() * 0.2), 1);
      ctx.fillRect(bx - bw2 / 2, by - bh2 / 2, bw2, bh2);
    }
  }

  if (w.rose) drawRose(ctx, w.rose.x, w.rose.y, w.rose.r, L);

  // The material itself over everything: grain, and papyrus fibres or foxing.
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.globalCompositeOperation = "multiply";
  ctx.drawImage(sheet(L, Math.ceil(canvas.width / 3), Math.ceil(canvas.height / 3)), 0, 0, canvas.width, canvas.height);
  ctx.globalCompositeOperation = "source-over";
  if (L.fibres) {
    ctx.scale(q, q);
    const fr = random(L.seed + 5);
    ctx.lineWidth = 0.5;
    ctx.strokeStyle = rgba(L.edge, 0.07);
    ctx.beginPath();
    for (let f = 0; f < 900; f++) {
      const y = fr() * WH;
      const x = fr() * WW;
      const len = 80 + fr() * 600;
      ctx.moveTo(x, y);
      ctx.lineTo(x + len, y + (fr() - 0.5) * 3);
    }
    ctx.stroke();
    ctx.setTransform(1, 0, 0, 1, 0, 0);
  }
  return canvas;
}

function drawRose(ctx: CanvasRenderingContext2D, x: number, y: number, r: number, L: Look) {
  ctx.save();
  ctx.translate(x, y);
  ctx.strokeStyle = rgba(L.ink, 0.7);
  ctx.lineWidth = 0.7;
  ctx.beginPath();
  ctx.arc(0, 0, r * 0.62, 0, Math.PI * 2);
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(0, 0, r * 0.68, 0, Math.PI * 2);
  ctx.stroke();
  for (let k = 0; k < 16; k++) {
    const a = (k * Math.PI) / 8 - Math.PI / 2;
    const len = k % 4 === 0 ? r : k % 2 === 0 ? r * 0.72 : r * 0.5;
    const half = k % 4 === 0 ? r * 0.11 : r * 0.07;
    const tipX = Math.cos(a) * len;
    const tipY = Math.sin(a) * len;
    for (const side of [-1, 1]) {
      const bx = Math.cos(a + (side * Math.PI) / 2) * half;
      const by = Math.sin(a + (side * Math.PI) / 2) * half;
      ctx.beginPath();
      ctx.moveTo(0, 0);
      ctx.lineTo(bx, by);
      ctx.lineTo(tipX, tipY);
      ctx.closePath();
      ctx.fillStyle = side < 0 ? rgba(L.ink, 0.75) : rgba(L.sheet, 0.9);
      ctx.fill();
      ctx.stroke();
    }
  }
  ctx.fillStyle = rgba(L.ink, 0.85);
  ctx.font = `600 ${Math.round(r * 0.26)}px "Iowan Old Style", Palatino, Georgia, serif`;
  ctx.textAlign = "center";
  ctx.fillText("N", 0, -r - 4);
  ctx.restore();
}

/** Grain, aged edges and (on paper) foxing, to multiply over the map. */
function sheet(L: Look, w: number, h: number): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  const ctx = c.getContext("2d")!;
  const img = ctx.createImageData(w, h);
  const reach = Math.min(w, h) * 0.16;
  const white: Rgb = [255, 255, 255];
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const n = fbm(x / 40, y / 40, 4);
      const toEdge = Math.min(x, y, w - 1 - x, h - 1 - y) / reach + (n - 0.5) * 0.7;
      const aged = 1 - clamp(toEdge, 0, 1);
      const base = mix(white, L.sheet, 0.55 + (n - 0.5) * 0.5);
      const col = mix(base, L.edge, aged * aged * 0.8);
      const g = 1 + (hash(x, y) - 0.5) * 0.05;
      const k = (y * w + x) * 4;
      img.data[k] = clamp(col[0] * g, 0, 255);
      img.data[k + 1] = clamp(col[1] * g, 0, 255);
      img.data[k + 2] = clamp(col[2] * g, 0, 255);
      img.data[k + 3] = 255;
    }
  }
  ctx.putImageData(img, 0, 0);
  if (L.engraved) {
    const r = random(L.seed + 9);
    for (let f = 0; f < 22; f++) {
      const x = r() * w;
      const y = r() * h;
      const rad = 4 + r() * 22;
      const g = ctx.createRadialGradient(x, y, 0, x, y, rad);
      g.addColorStop(0, `rgba(170, 120, 60, ${0.08 + r() * 0.1})`);
      g.addColorStop(1, "rgba(170, 120, 60, 0)");
      ctx.fillStyle = g;
      ctx.fillRect(x - rad, y - rad, 2 * rad, 2 * rad);
    }
  }
  return c;
}

// --- Public ----------------------------------------------------------------------

const worlds = new Map<MapStyle, World>();
const paintings = new Map<string, HTMLCanvasElement>();

/**
 * Draws the era's map over the whole canvas, scaled to cover it. The canvas
 * is `dpr` canvas pixels per CSS pixel. The map is generated and painted once
 * per era and resolution, then reused.
 */
export function drawTheatre(canvas: HTMLCanvasElement, style: MapStyle) {
  let world = worlds.get(style);
  if (!world) worlds.set(style, (world = generate(LOOKS[style])));
  const cover = Math.max(canvas.width / WW, canvas.height / WH);
  const q = clamp(Math.ceil(cover * 4) / 4, 1, 2);
  const key = `${style}@${q}`;
  let painting = paintings.get(key);
  if (!painting) paintings.set(key, (painting = paint(world, q)));
  const ctx = canvas.getContext("2d")!;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  const w = WW * cover;
  const h = WH * cover;
  ctx.drawImage(painting, (canvas.width - w) / 2, (canvas.height - h) / 2, w, h);
  // Darken the edges a little, so the menu reads well over the map.
  const g = ctx.createRadialGradient(
    canvas.width * 0.55,
    canvas.height * 0.5,
    Math.min(canvas.width, canvas.height) * 0.35,
    canvas.width * 0.55,
    canvas.height * 0.5,
    Math.max(canvas.width, canvas.height) * 0.75,
  );
  g.addColorStop(0, "rgba(20, 14, 8, 0)");
  g.addColorStop(1, "rgba(20, 14, 8, 0.45)");
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, canvas.width, canvas.height);
}
