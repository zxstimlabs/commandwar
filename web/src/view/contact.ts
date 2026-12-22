import { penetration, type Bounds } from "../formation";
import type { Vec2 } from "../generated/Vec2";

/** Only observed, formed units participate. Never feed the display solution
 * back into orders, movement, visibility, or the next simulation frame. */
export type Front = Bounds & { own: boolean };

export function separateFronts(reports: Front[], field: { width: number; height: number }) {
  const marks = reports.map(u => ({ ...u, pos: { ...u.pos } }));
  const pairs: [number, number][] = [];
  // A marker can move by at most half its shorter side. Cull pairs whose
  // bounding circles cannot meet, even after their neighbours press them.
  const radii = marks.map(u => (Math.hypot(u.width, u.depth) + Math.min(u.width, u.depth)) / 2 + 4);
  for (let i = 0; i < marks.length; i++) {
    for (let j = i + 1; j < marks.length; j++) {
      const a = marks[i].pos, b = marks[j].pos;
      if ((a.x - b.x) ** 2 + (a.y - b.y) ** 2 <= (radii[i] + radii[j]) ** 2) pairs.push([i, j]);
    }
  }

  function yieldToContact(i: number, axis: Vec2, distance: number) {
    const u = marks[i], base = reports[i];
    const limit = Math.min(base.width, base.depth) / 2;
    const dx = u.pos.x + axis.x * distance - base.pos.x;
    const dy = u.pos.y + axis.y * distance - base.pos.y;
    const scale = limit / Math.max(.01, limit, Math.hypot(dx, dy));
    const x = Math.min(field.width, Math.max(0, base.pos.x + dx * scale));
    const y = Math.min(field.height, Math.max(0, base.pos.y + dy * scale));
    // When the anchors resist further displacement, shorten the marker
    // along the crowded axis. Keep the emblem readable even in a crush.
    const left = distance - ((x - u.pos.x) * axis.x + (y - u.pos.y) * axis.y);
    u.pos.x = x;
    u.pos.y = y;
    if (Math.abs(left) > .01) {
      const amount = 2 * Math.abs(left);
      u.width = Math.max(base.width * .55, u.width - amount * Math.abs(u.facing.x * axis.y - u.facing.y * axis.x));
      u.depth = Math.max(base.depth * .72, u.depth - amount * Math.abs(u.facing.x * axis.x + u.facing.y * axis.y));
    }
  }

  // Alternating passes distribute pressure through several lines without
  // favouring the first unit in the roster. Enemies meet edge to edge.
  for (let pass = 0; pass < 8; pass++) {
    let moved = false;
    for (let k = 0; k < pairs.length; k++) {
      const [i, j] = pairs[pass % 2 ? pairs.length - 1 - k : k];
      const hit = penetration(marks[i], marks[j], marks[i].own === marks[j].own ? 7 : 0);
      if (!hit) continue;
      yieldToContact(i, hit, -hit.depth / 2);
      yieldToContact(j, hit, hit.depth / 2);
      moved = true;
    }
    if (!moved) break;
  }
  return marks;
}
