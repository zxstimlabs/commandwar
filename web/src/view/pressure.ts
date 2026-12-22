// One bit per edge. A defender can have more than one active at once.
export const FRONT = 1, RIGHT = 2, REAR = 4, LEFT = 8;
export const EDGES = [FRONT, RIGHT, REAR, LEFT];

/** Use the general's observed bearing, with the same 60° half-angle as
 * WarComputer's front and rear arcs. Map coordinates increase downwards. */
export function pressuredEdge(fx: number, fy: number, dx: number, dy: number) {
  const length = Math.hypot(dx, dy) * Math.hypot(fx, fy);
  if (length < .001) return 0;
  const along = fx * dx + fy * dy;
  if (along >= length * .5) return FRONT;
  if (along <= -length * .5) return REAR;
  return fx * dy - fy * dx > 0 ? RIGHT : LEFT;
}

export function pressureText(mask: number) {
  const edges: string[] = [];
  if (mask & FRONT) edges.push("front");
  if ((mask & LEFT) && (mask & RIGHT)) edges.push("both flanks");
  else if (mask & LEFT) edges.push("left flank");
  else if (mask & RIGHT) edges.push("right flank");
  if (mask & REAR) edges.push("rear");
  return edges.length ? "Engaged · " + edges.join(" + ") : "";
}

/** Trace a short section of the actual silhouette. Cast rays from its
 * centre so the highlights follow tapered, rounded and concave markers. */
export function edgePath(points: number[], edge: number, w: number, h: number) {
  const nx = Number(edge === RIGHT) - Number(edge === LEFT);
  const ny = Number(edge === REAR) - Number(edge === FRONT);
  const path: number[] = [];
  for (let k = -6; k <= 6; k++) {
    const x = (nx - ny * k * .12) * w, y = (ny + nx * k * .12) * h;
    let nearest = Infinity;
    for (let i = 0, j = points.length - 2; i < points.length; j = i, i += 2) {
      const ax = points[j], ay = points[j + 1];
      const dx = points[i] - ax, dy = points[i + 1] - ay;
      const det = x * dy - y * dx;
      if (Math.abs(det) < 1e-7) continue;
      const t = (ax * dy - ay * dx) / det;
      const u = (ax * y - ay * x) / det;
      if (t > 0 && u >= -1e-6 && u <= 1.000001) nearest = Math.min(nearest, t);
    }
    if (Number.isFinite(nearest)) path.push(x * nearest, y * nearest);
  }
  return { path, nx, ny };
}
