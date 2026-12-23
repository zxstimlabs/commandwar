import { expect, test } from "bun:test";
import type { TableArt } from "../src/battles";
import type { Frame, FromWorker } from "../src/protocol";
import { reconnaissance } from "../src/recon";

type Ready = Extract<FromWorker, {type: "ready"}>;
const fields = ["id","side","type","x","y","sight","lost","age","err","group","blo","bhi","src","arrived","from"];
function setup(deployment = "briefing") {
  return reconnaissance({
    info: {
      tick_secs: 1, sides: [{ id: 0 }, { id: 1 }], types: [{ tags: ["mounted"] }, { tags: ["foot"] }],
      briefing: [{ contact: 1, by: "Tychaeus", x: 500, y: 490, age: 720, type: 0, error: 326, blocks: [1, 5] }],
    },
    def: { art: { table: {
      fog: { deployment, labels: { mounted: "Horse", foot: "Foot" }, stale_after: 60 },
      council: { reports: [[], [
        { intel: 0, area: { rx: 235, ry: 326 } },
        { area: { x: 1700, y: 1200, rx: 150, ry: 150 } },
      ]] },
    } } },
    contactFields: fields, unitFields: ["order", "target", "fire", "ox", "oy"],
    courierFields: ["order", "ox", "oy"],
  } as unknown as Ready, 1)!;
}
function horse(id: number, overrides: Record<string, number> = {}) {
  const row: Record<string, number> = {
    id, side: 0, type: 0, x: 400 + 45*id, y: 483, sight: 1, lost: 0, age: 0,
    err: 60, group: 1, blo: 1, bhi: 4, src: 0, arrived: 0, from: -1, ...overrides,
  };
  return fields.map(k => row[k]);
}
function frame(tick: number, rows: number[][]): Frame {
  return {
    type: "frame", phase: { phase: "Battle" }, tick, tickFraction: 0,
    contacts: new Float32Array(rows.flat()), engagements: new Uint32Array(),
    units: new Float32Array(), couriers: new Float32Array(), leaders: new Float32Array(),
    generals: new Float32Array(), events: [], summary: [],
  };
}

test("only the general’s briefing survives deployment and the opening pause", () => {
  const view = setup();
  for (const tick of [-1, 0, 1]) {
    const f = frame(Math.max(tick, 0), [horse(7, { age: Math.max(tick, 0), group: 0 }), horse(8, { age: 10 })]);
    if (tick < 0) f.phase = { phase: "Deployment" };
    view.project(f);
    expect(f.contacts.length).toBe(0);
    expect(view.canAttack(7)).toBe(false);
    expect(f.estimates).toHaveLength(1);
    expect(f.estimates![0]).toMatchObject({ x: 500, y: 490, rx: 235, ry: 326, tag: "mounted",
      age: 720 + f.tick, contact: 1, report: 0, blocks: [1,5] });
  }
  const lost = frame(400, [horse(1, { lost: 1, age: 1120 })]);
  view.project(lost);
  expect(lost.estimates).toEqual([]);
});

test("a group stays uncertain even with a small error and a visible engagement", () => {
  const view = setup();
  const f = frame(100, [horse(2, { err: 1, age: 80, src: 1, arrived: 15 })]);
  f.engagements = Uint32Array.of(0,2,1);
  view.project(f);
  expect(f.estimates![0]).toMatchObject({ blocks: [1,4], stale: true,
    source: "Field report · Seen 1m 20s ago · 1m 5s in transit" });
  expect(f.contacts.length).toBe(0);
  expect(f.engagements.length).toBe(0);
  expect(view.canAttack(2)).toBe(false);
});

test("only resolved contacts can be targeted and stale orders reveal no coordinates", () => {
  const view = setup();
  const f = frame(8, [horse(1), horse(9, { group: 0, from: 1, err: 90 }), horse(5, { from: 1 })]);
  f.engagements = Uint32Array.of(0,1,0, 0,9,2);
  f.units = Float32Array.of(2,9,9,123,456);
  view.project(f);
  expect(f.estimates!.map(e => [e.contact,e.from])).toEqual([[1,-1],[5,1]]);
  expect([...f.contacts]).toEqual(horse(9, { group: 0, from: 1, err: 90 }));
  expect([...f.engagements]).toEqual([0,9,2]);
  expect(view.canAttack(9)).toBe(true);
  const gone = frame(500, [horse(9, { group: 0, lost: 1, age: 490 })]);
  gone.units = f.units;
  gone.couriers = Float32Array.of(2,123,456);
  gone.generals = Float32Array.of(75,90,0,10,20,1);
  view.project(gone);
  expect(view.canAttack(9)).toBe(false);
  expect([...gone.units]).toEqual([2,-1,-1,NaN,NaN]);
  expect([...gone.couriers]).toEqual([2,NaN,NaN]);
  expect([...gone.generals]).toEqual([NaN,NaN,0,10,20,1]);
  expect(gone.estimates).toEqual([]);
});

test("a pack can show live contacts in camp without exposing unresolved formations", () => {
  const view = setup("observed");
  const f = frame(0, [horse(4), horse(5, { group: 0 })]);
  f.phase = { phase: "Deployment" };
  view.project(f);
  expect(view.canAttack(4)).toBe(false);
  expect(view.canAttack(5)).toBe(true);
  expect(f.estimates![0].contact).toBe(4);
});
