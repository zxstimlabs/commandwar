import type { MarkerShape } from "../battles";

/** Local front is -Y. The leading edges are always the first segment(s)
 * of the perimeter, so edging, picking and deployment previews agree. */
export function footprint(shape: MarkerShape, w: number, h: number) {
  if (shape === "round") {
    const points: number[] = [];
    for (let i = 0; i < 48; i++) {
      const a = (i - 6) * Math.PI / 24;
      points.push(w * Math.sin(a), -h * Math.cos(a));
    }
    return { points, front: 12 };
  }
  if (shape === "wedge") return {
    points: [-w, h, 0, -h, w, h, 0, .75 * h], front: 2,
  };
  if (shape === "chevron") return {
    points: [-w, -.45*h, -.26*w, -h, .26*w, -h, w, -.45*h, .9*w, h, 0, .62*h, -.9*w, h], front: 3,
  };
  return { points: [-w, -h, w, -h, w, h, -w, h], front: 1 };
}

/** Squared distance to a closed polygon, including concave rears. */
export function distanceToMark(points: number[], x: number, y: number) {
  let inside = false, nearest = Infinity;
  for (let j = points.length - 2, i = 0; i < points.length; j = i, i += 2) {
    const ax = points[j], ay = points[j + 1], bx = points[i], by = points[i + 1];
    const dx = bx - ax, dy = by - ay;
    if ((ay > y) !== (by > y) && x < ax + dx * (y - ay) / dy) inside = !inside;
    const t = Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / (dx*dx + dy*dy || 1)));
    nearest = Math.min(nearest, (x - ax - dx*t) ** 2 + (y - ay - dy*t) ** 2);
  }
  return inside ? 0 : nearest;
}
