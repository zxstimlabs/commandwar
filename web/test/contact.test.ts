import { expect, test } from "bun:test";
import { occupied, penetration, snapDeployment } from "../src/formation";
import { separateFronts, type Front } from "../src/view/contact";

const field = { width: 1200, height: 800 };
const zone = { min: { x: 50, y: 50 }, max: { x: 1150, y: 750 } };
const front = (x: number, y: number, own = true, angle = own ? 0 : Math.PI): Front => ({
  pos: { x, y }, width: 220, depth: 70, own,
  facing: { x: Math.sin(angle), y: -Math.cos(angle) },
});

test("formed enemies stop at a shared edge without modifying the reports", () => {
  const reports = [front(400, 410), front(400, 360, false)];
  const [a, b] = separateFronts(reports, field);
  expect(a.pos.y).toBeCloseTo(420);
  expect(b.pos.y).toBeCloseTo(350);
  expect(a.width).toBe(220);
  expect(penetration(a, b)).toBeUndefined();
  expect(reports[0].pos.y).toBe(410);
  expect(reports[1].pos.y).toBe(360);
  expect(separateFronts(reports, field)).toEqual([a, b]);
});

test("friends leave a narrow lane and clear units do not move", () => {
  const reports = [front(400, 300), front(590, 300), front(830, 490)];
  const [a, b, c] = separateFronts(reports, field);
  expect(b.pos.x - a.pos.x).toBeCloseTo(227);
  expect(a.pos.y).toBe(300);
  expect(c).toEqual(reports[2]);
});

test("turning into a neighbour needs clearance even when the initial line fits", () => {
  const other = front(400, 400);
  expect(occupied([front(400, 300)], [other])).toBe(false);
  expect(occupied([front(400, 300, true, Math.PI/4)], [other])).toBe(true);
  expect(occupied([front(400, 300, true, Math.PI/4), other], [])).toBe(true);
});

test("a compact fight keeps all centres near their reports and reduces penetration", () => {
  const reports = [front(4, 8), front(4, 8, false), front(80, 100, false, 2.7),
    front(131, 132, true, .7), front(172, 208, true, .3)];
  const pressure = (units: Front[]) => units.reduce((total, a, i) =>
    total + units.slice(i + 1).reduce((sum, b) => sum + (penetration(a, b)?.depth ?? 0), 0), 0);
  const marks = separateFronts(reports, field);
  expect(pressure(marks)).toBeLessThan(pressure(reports) * .45);
  marks.forEach((m, i) => {
    const p = reports[i].pos;
    expect(Math.hypot(m.pos.x - p.x, m.pos.y - p.y)).toBeLessThanOrEqual(35.0001);
    expect(m.pos.x).toBeGreaterThanOrEqual(0);
    expect(m.pos.y).toBeGreaterThanOrEqual(0);
    expect(m.facing).toEqual(reports[i].facing);
    expect(m.width).toBeGreaterThanOrEqual(121);
    expect(m.depth).toBeGreaterThanOrEqual(50);
  });
});

test("dragging a group onto an occupied rank snaps the whole group together", () => {
  const moving = [front(200, 600), front(450, 600)];
  const fixed = [front(200, 300), front(450, 300, true, .45)];
  const offset = snapDeployment(moving, fixed, zone, { x: 0, y: -300 })!;
  const placed = moving.map(u => ({ ...u, pos: { x: u.pos.x + offset.x, y: u.pos.y + offset.y } }));
  expect(occupied(placed, fixed)).toBe(false);
  expect(placed[1].pos.x - placed[0].pos.x).toBeCloseTo(250);
  expect(snapDeployment(moving, [], zone, { x: 800, y: 0 })).toEqual({ x: 700, y: 0 });
  expect(snapDeployment([front(200, 300)], fixed, { min: { x: 200, y: 300 }, max: { x: 200, y: 300 } }, { x: 0, y: 0 })).toBeUndefined();
});
