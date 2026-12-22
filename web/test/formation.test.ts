import { expect, test } from "bun:test";
import { layLine, type Footprint } from "../src/formation";

const zone = { min: { x: 0, y: 0 }, max: { x: 1000, y: 700 } };
const troops = [3, 1, 0, 2].map((slot): Footprint => ({
  slot, width: 100, depth: 60, form: 1, facing: { x: 0, y: -1 }, pos: { x: slot * 130, y: 50 },
}));
const a = { x: 50, y: 100 }, b = { x: 900, y: 100 };

test("a long line fills the stroke and preserves unit ordering", () => {
  const line = layLine(a, b, troops, zone, [], false, false);
  expect(line.error).toBeUndefined();
  expect(line.places.map(p => p.slot)).toEqual([0, 1, 2, 3]);
  expect(line.places.map(p => p.pos.x)).toEqual([100, 350, 600, 850]);
  expect(line.facing.y).toBe(-1);
  expect(line.gap).toBe(150);
  expect(layLine(a, b, troops, zone, [], false, true).gap).toBe(30);
});

test("reverse and flip keep the opposite front, including diagonals", () => {
  const end = { x: 520, y: 570 };
  const forward = layLine(a, end, troops, zone, [], false, false);
  const flip = layLine(a, end, troops, zone, [], true, false);
  const reverse = layLine(end, a, troops, zone, [], false, false);
  expect(flip.facing).toEqual(reverse.facing);
  expect(flip.facing.x).toBe(-forward.facing.x);
  expect(flip.places.map(p => p.pos)).toEqual(forward.places.map(p => p.pos));
});

test("short strokes wrap whole units behind the front, rejecting out-of-zone ranks", () => {
  const end = { x: 280, y: 100 };
  const line = layLine(a, end, troops, zone, [], false, false);
  expect(line.rows).toBe(2);
  expect(line.places.map(p => p.pos.y)).toEqual([100, 100, 192, 192]);
  expect(layLine(a, { x: 110, y: 100 }, troops, zone, [], true, false).error).toMatch(/Outside/);
});

test("a rotated stationary formation blocks the line, and empty selections do not deploy", () => {
  const blocker = { ...troops[0], pos: { x: 150, y: 156 }, facing: { x: .6, y: .8 } };
  expect(layLine(a, b, troops, zone, [blocker], false, false).error).toMatch(/Overlaps/);
  expect(layLine(a, b, [], zone, [], false, false).error).toMatch(/No troops/);
});
