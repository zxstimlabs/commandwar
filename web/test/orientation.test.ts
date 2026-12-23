import { expect, test } from "bun:test";
import type { Command } from "../src/generated/Command";
import type { Frame } from "../src/protocol";
import { bearing, turnCommand, turnPoint, turnTable } from "../src/orientation";

const map = { width: 2700, height: 1650 };
const unit = 1, pos = { x: 760, y: 350 }, facing = { x: 1, y: -1 };
const dest = { x: 1940, y: 1300 };

test("north is down on the northern general's desk, including ruler bearings", () => {
  expect(turnPoint(map, pos)).toEqual(dest);
  expect(bearing(0, 10, true)).toBe(0);
  expect(bearing(0, -10, false)).toBe(0);
  expect(bearing(5, 0, true)).toBe(270);
  expect(bearing(-5, 0, true)).toBe(90);
  expect(bearing(-5, 5, true)).toBe(45);
});

test("half turns preserve targets, radii, arrival facings, limits and trigger positions", () => {
  const commands: Command[] = [
    { type: "Deploy", unit, pos, facing },
    { type: "MoveGeneral", to: pos },
    { type: "Order", unit, order: { kind: "Move", to: pos, facing } },
    { type: "Order", unit, order: { kind: "Attack", target: 19 } },
    { type: "Order", unit, order: { kind: "Guard", at: pos, radius: 80, facing } },
    { type: "Direct", leader: 2, directive: {
      at: pos, task: "Screen", width: 40, facing, limit: { from: pos, to: dest },
      trigger: { kind: "EnemyNear", at: dest, radius: 250 },
    } },
  ];
  expect(turnCommand(map, commands[0])).toMatchObject({ pos: dest, facing: { x: -1, y: 1 } });
  expect(turnCommand(map, commands[5])).toMatchObject({ directive: { at: dest, trigger: { at: pos, radius: 250 } } });
  for (const cmd of commands) expect(turnCommand(map, turnCommand(map, cmd))).toEqual(cmd);
});

test("the field, deployment zone, intelligence and order positions share one orientation", () => {
  const zone = { min: { x: 210, y: 120 }, max: { x: 2490, y: 720 } };
  const field = { ...map, heights: [1,2,3,4,5,6], terrain: [1,0] };
  const side = { deploy_zone: zone };
  const briefing = [{ ...pos, age: 720, error: 325 }];
  const orient = turnTable({
    info: { map: field, sides: [side], briefing }, unitFields: ["fy","x","men","y","ofx","oy"],
    leaderFields: ["ax","ay"], courierFields: ["ox","oy"], contactFields: ["id","x","y"],
  } as Parameters<typeof turnTable>[0]);
  expect(side.deploy_zone).toEqual({ min: { x: 210, y: 930 }, max: { x: 2490, y: 1530 } });
  expect(briefing).toEqual([{ ...dest, age: 720, error: 325 }]);
  expect(field.terrain).toEqual([0,1]);
  expect(field.heights).toEqual([6,5,4,3,2,1]);
  const f = {
    units: Float32Array.of(1,760,300,350,-1,330), leaders: Float32Array.of(760,350),
    couriers: Float32Array.of(760,350), generals: Float32Array.of(760,350,1),
    contacts: Float32Array.of(17,760,350,18,0,0), fog: Uint8Array.of(0,1),
  } as Frame;
  orient.frame(f);
  expect([...f.units]).toEqual([-1,1940,300,1300,1,1320]);
  expect([...f.contacts]).toEqual([17,1940,1300,18,2700,1650]);
  expect([...f.leaders]).toEqual([1940,1300]);
  expect([...f.couriers]).toEqual([1940,1300]);
  expect([...f.generals]).toEqual([1940,1300,1]);
  expect([...f.fog!]).toEqual([1,0]);
});

test("Hannibal's drill line, rally point and facing rotate together", () => {
  const command: Command = { type: "Drill", unit, drill: {
    form: 1, when: { sees: ["mounted"], across: [pos,dest], within: 200 },
    then: { kind: "Guard", at: dest, facing, radius: 150 },
  } };
  const turned = turnCommand(map, command);
  expect(turned).toMatchObject({ drill: {
    when: { across: [dest,pos], within: 200 },
    then: { at: pos, facing: { x: -1, y: 1 }, radius: 150 },
  } });
  expect(turnCommand(map, turned)).toEqual(command);
  const clear: Command = { type: "Drill", unit, drill: null };
  expect(turnCommand(map, clear)).toEqual(clear);
});
