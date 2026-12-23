import { expect, test } from "bun:test";
import { distanceToMark, footprint } from "../src/view/footprint";
import { EDGES, FRONT, LEFT, REAR, RIGHT, edgePath, pressuredEdge, pressureText } from "../src/view/pressure";

test("engaged edges are relative to the defender, even when facing down the map", () => {
  expect(pressuredEdge(0, -1, 50, 0)).toBe(RIGHT);
  expect(pressuredEdge(0, 1, 50, 0)).toBe(LEFT);
  expect(pressuredEdge(1, 0, 1, 1.73)).toBe(FRONT);
  expect(pressuredEdge(1, 0, 1, 1.74)).toBe(RIGHT);
  expect(pressuredEdge(1, 0, -1, -1.74)).toBe(LEFT);
  expect(pressuredEdge(1, 0, -1, -1.73)).toBe(REAR);
  expect(pressuredEdge(0, 0, 1, 0)).toBe(0);
  expect(pressuredEdge(1, 0, 0, 0)).toBe(0);
});

test("both flanks can light independently without double counting the same edge", () => {
  const left = pressuredEdge(1, 1, 10, -10);
  const right = pressuredEdge(1, 1, -10, 10);
  expect(pressureText(0)).toBe("");
  expect(pressureText(left | left)).toBe("Engaged · left flank");
  expect(pressureText(right)).toBe("Engaged · right flank");
  expect(pressureText(left | right)).toBe("Engaged · both flanks");
  expect(pressureText(FRONT | REAR)).toBe("Engaged · front + rear");
  expect(pressureText(FRONT | left | right | REAR)).toBe("Engaged · front + both flanks + rear");
});

test("pressure strokes follow the actual outline including curved and concave edges", () => {
  for (const shape of ["box", "round", "wedge", "chevron"] as const) {
    const { points } = footprint(shape, 100, 35);
    for (const edge of EDGES) {
      const { path, nx, ny } = edgePath(points, edge, 100, 35);
      expect(path.length).toBeGreaterThanOrEqual(6);
      for (let i = 0; i < path.length; i += 2) {
        const x = path[i], y = path[i + 1];
        expect(x * nx + y * ny).toBeGreaterThan(0);
        expect(distanceToMark(points, x, y)).toBeCloseTo(0, 8);
        expect(distanceToMark(points, x * 1.01, y * 1.01)).toBeGreaterThan(0);
      }
    }
  }
});

test("an offset clash across a broad front is frontal until an attacker works around the end", () => {
  expect(pressuredEdge(0, -1, 95, -50, 230, 68)).toBe(FRONT);
  expect(pressuredEdge(0, -1, 160, -45, 230, 68)).toBe(RIGHT);
  expect(pressuredEdge(0, -1, -160, 15, 230, 68)).toBe(LEFT);
  expect(pressuredEdge(0, -1, 95, 50, 230, 68)).toBe(REAR);
});
