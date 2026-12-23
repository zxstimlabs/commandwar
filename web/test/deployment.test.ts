import { expect, test } from "bun:test";
import { centredRank, Deployment } from "../src/deployment";
import { layLine } from "../src/formation";

test("no setup positions are revealed while waiting for a placement", () => {
  const tray = new Deployment(3);
  const old = { x: 100, y: 100 };
  tray.confirm(() => old);
  expect(tray.waiting.size).toBe(3);
  tray.place(1, { x: 400, y: 300 });
  tray.confirm(() => old);
  expect(tray.waiting.size).toBe(3);
  tray.confirm(() => ({ x: 400, y: 300 }));
  expect(tray.pick([0, 1, 2])).toEqual([0, 2]);
  expect(tray.pick([1])).toEqual([1]);
  tray.lift(1);
  expect(tray.pick([0, 1, 2])).toEqual([0, 1, 2]);
});

test("lifting before a reply keeps a formation in camp", () => {
  const tray = new Deployment(1);
  const at = { x: 320, y: 90 };
  tray.place(0, at);
  tray.lift(0);
  tray.confirm(() => at);
  expect(tray.waiting.size).toBe(1);
  tray.place(0, at);
  tray.confirm(() => at);
  expect(tray.waiting.size).toBe(0);
});

test("a tap deploys a mixed rank about the pointer with consistent gaps", () => {
  const at = { x: 620, y: 500 };
  const units = [120, 200, 200].map((width, slot) => ({
    slot, pos: at, facing: { x: 0, y: -1 }, form: 0, depth: 60, width,
  }));
  const { start, end } = centredRank(at, units);
  const zone = { min: { x: 0, y: 0 }, max: { x: 1200, y: 700 } };
  const line = layLine(start, end, units, zone, [], false, false);
  expect(line.error).toBeUndefined();
  expect(line.rows).toBe(1);
  expect(line.gap).toBe(12);
  expect(line.places.map(u => u.pos.x)).toEqual([408, 580, 792]);
  expect(layLine(start, end, units, zone, line.places, false, false).error).toBeTruthy();
});
