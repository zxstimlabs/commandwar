import { expect, test } from "bun:test";
import { distanceToMark, footprint } from "../src/view/footprint";

test("the gold front and each outline span the reported footprint", () => {
  for (const shape of ["box", "round", "wedge", "chevron"] as const) {
    const { points, front } = footprint(shape, 100, 34);
    const xs = points.filter((_, i) => i % 2 === 0);
    const ys = points.filter((_, i) => i % 2 === 1);
    expect([Math.min(...xs), Math.max(...xs)]).toEqual([-100, 100]);
    expect([Math.min(...ys), Math.max(...ys)]).toEqual([-34, 34]);
    expect(Math.min(...ys.slice(0, front + 1))).toBe(-34);
    expect(distanceToMark(points, 0, 0)).toBe(0);
    expect(distanceToMark(points, 0, -39)).toBeCloseTo(25);
  }
});

test("picking follows the curved sides, tapered wings and concave rear", () => {
  const distance = (shape: Parameters<typeof footprint>[0], x: number, y: number) =>
    distanceToMark(footprint(shape, 100, 40).points, x, y);
  expect(distance("box", 83, -28)).toBe(0);
  expect(distance("round", 83, -28)).toBeGreaterThan(0);
  expect(distance("wedge", 70, -20)).toBeGreaterThan(0);
  expect(distance("wedge", 70, 29)).toBe(0);
  expect(distance("chevron", 0, 35)).toBeGreaterThan(0);
  expect(distance("chevron", 80, 35)).toBe(0);
});
