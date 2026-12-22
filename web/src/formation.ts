import type { Vec2 } from "./generated/Vec2";
import type { Rect } from "./generated/Rect";

export type Footprint = { slot: number; pos: Vec2; facing: Vec2; width: number; depth: number; form: number };
export type LinePlan = {
  start: Vec2; end: Vec2; facing: Vec2; places: Footprint[];
  rows: number; gap: number; length: number; error?: string;
};

const dot = (a: Vec2, b: Vec2) => a.x * b.x + a.y * b.y;
const right = (v: Vec2) => ({ x: -v.y, y: v.x });
const inside = (p: Vec2, zone: Rect) => p.x >= zone.min.x && p.x <= zone.max.x && p.y >= zone.min.y && p.y <= zone.max.y;

export type Bounds = Pick<Footprint, "pos" | "facing" | "width" | "depth">;
const span = (u: Bounds, axis: Vec2) =>
  (u.width * Math.abs(u.facing.x * axis.y - u.facing.y * axis.x) + u.depth * Math.abs(dot(u.facing, axis))) / 2;

/** Smallest separating translation, directed from a to b. Both facing
 * vectors are unit length. The same four axes work at any turn angle. */
export function penetration(a: Bounds, b: Bounds, gap = 0) {
  const x = b.pos.x - a.pos.x, y = b.pos.y - a.pos.y;
  if (Math.max(Math.abs(x), Math.abs(y)) > (a.width + b.width + a.depth + b.depth) / 2 + gap) return;
  let depth = Infinity, nx = 0, ny = 0;
  for (const axis of [a.facing, b.facing, right(a.facing), right(b.facing)]) {
    const d = x * axis.x + y * axis.y;
    const overlap = span(a, axis) + span(b, axis) + gap - Math.abs(d);
    if (overlap <= .01) return;
    if (overlap < depth) {
      depth = overlap;
      const sign = d < 0 ? -1 : 1;
      nx = sign * axis.x;
      ny = sign * axis.y;
    }
  }
  return { x: nx, y: ny, depth };
}

export function occupied(moving: Bounds[], fixed: Bounds[]) {
  return moving.some((a, i) => fixed.some(b => penetration(a, b)) ||
    moving.some((b, j) => j < i && penetration(a, b)));
}

/** Pick one translation for the entire selection. Try the nearest clear
 * edge on each axis of a blocker, including the other side of a full rank.
 * If the formation cannot fit nearby, the caller retains its last safe spot. */
export function snapDeployment(units: Bounds[], fixed: Bounds[], zone: Rect, requested: Vec2) {
  if (!units.length) return;
  const clamp = (v: number, min: number, max: number) => Math.max(min, Math.min(max, v));
  const minX = zone.min.x - Math.min(...units.map(u => u.pos.x));
  const maxX = zone.max.x - Math.max(...units.map(u => u.pos.x));
  const minY = zone.min.y - Math.min(...units.map(u => u.pos.y));
  const maxY = zone.max.y - Math.max(...units.map(u => u.pos.y));
  if (minX > maxX || minY > maxY) return;
  const pending: (Vec2 & { cost: number })[] = [];
  const seen = new Set<string>();
  function offer(x: number, y: number) {
    x = clamp(x, minX, maxX);
    y = clamp(y, minY, maxY);
    const key = Math.round(x * 10) + "/" + Math.round(y * 10);
    if (seen.has(key)) return;
    seen.add(key);
    pending.push({ x, y, cost: (x - requested.x) ** 2 + (y - requested.y) ** 2 });
  }
  offer(requested.x, requested.y);
  search: for (let i = 0; i < 24 && pending.length; i++) {
    pending.sort((a, b) => b.cost - a.cost);
    const { x, y } = pending.pop()!;
    for (const u of units) {
      const at = { ...u, pos: { x: u.pos.x + x, y: u.pos.y + y } };
      for (const b of fixed) {
        if (!penetration(at, b)) continue;
        for (const axis of [u.facing, b.facing, right(u.facing), right(b.facing)]) {
          const reach = span(u, axis) + span(b, axis) + 6;
          const center = dot(b.pos, axis) - dot(at.pos, axis);
          for (const d of [center + reach, center - reach]) offer(x + axis.x * d, y + axis.y * d);
        }
        continue search;
      }
    }
    return { x, y };
  }
}

/** The drag describes the centre line of the first rank. A shorter stroke
 * wraps whole units into successive ranks, keeping their relative order. */
export function layLine(start: Vec2, end: Vec2, units: Footprint[], zone: Rect, fixed: Footprint[],
  flip: boolean, keepSpacing: boolean): LinePlan {
  const dx = end.x - start.x, dy = end.y - start.y;
  const length = Math.hypot(dx, dy);
  const along = length ? { x: dx / length, y: dy / length } : { x: 1, y: 0 };
  const facing = flip ? right(along) : { x: along.y, y: -along.x };
  const centre = { x: (start.x + end.x) / 2, y: (start.y + end.y) / 2 };
  const ordered = [...units].sort((a, b) => dot(a.pos, along) - dot(b.pos, along));
  const places: Footprint[] = [];
  const plan: LinePlan = { start, end, facing, places, rows: 0, gap: 0, length };
  let offset = 0;
  while (ordered.length) {
    const row = [ordered.shift()!];
    let occupied = row[0].width;
    while (ordered.length && occupied + ordered[0].width + row.length * 10 <= length) {
      occupied += ordered[0].width;
      row.push(ordered.shift()!);
    }
    const natural = row.slice(1).map((u, i) =>
      Math.max(10, dot(u.pos, along) - dot(row[i].pos, along) - (row[i].width + u.width) / 2));
    const gaps = natural.map(g => keepSpacing ? g : (length - occupied) / (row.length - 1));
    const span = occupied + gaps.reduce((a, b) => a + b, 0);
    if (!plan.rows) {
      plan.length = span;
      plan.gap = gaps.length ? (span - occupied) / gaps.length : 0;
    }
    let x = -span / 2;
    for (const [j, unit] of row.entries()) {
      const d = x + unit.width / 2;
      const pos = { x: centre.x + along.x * d - facing.x * offset, y: centre.y + along.y * d - facing.y * offset };
      places.push({ ...unit, facing, pos });
      x += unit.width + (gaps[j] ?? 0);
    }
    offset += Math.max(...row.map(u => u.depth)) / 2 + 32 + (ordered.length ? Math.max(...ordered.map(u => u.depth)) / 2 : 0);
    plan.rows++;
  }
  if (!places.length) plan.error = "No troops available";
  else if (![start, end, ...places.map(p => p.pos)].every(p => inside(p, zone))) plan.error = "Outside the deployment area";
  else if (occupied(places, fixed)) plan.error = "Overlaps another formation";
  return plan;
}
