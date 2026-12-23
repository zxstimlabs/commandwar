import type { BattleInfo } from "./generated/BattleInfo";
import type { Command } from "./generated/Command";
import type { Order } from "./generated/Order";
import type { Vec2 } from "./generated/Vec2";
import type { Frame, FromWorker } from "./protocol";

type Ready = Extract<FromWorker, { type: "ready" }>;
type Size = Pick<BattleInfo["map"], "width" | "height">;

export function turnPoint({ width, height }: Size, p: Vec2): Vec2 {
  return { x: width - p.x, y: height - p.y };
}

export function bearing(dx: number, dy: number, northAtBottom: boolean) {
  return Math.round(Math.atan2(dx, -dy) * 180 / Math.PI + (northAtBottom ? 540 : 360)) % 360;
}

// A half turn is its own inverse. Keep simulation coordinates on the WASM
// side of the worker boundary and all table interactions in the player's view.
export function turnCommand(map: Size, command: Command): Command {
  const point = (p: Vec2) => turnPoint(map, p);
  const face = (v: Vec2) => ({ x: -v.x, y: -v.y });
  const order = (o: Order): Order => {
    if (o.kind === "Move") return { ...o, to: point(o.to), facing: o.facing && face(o.facing) };
    if (o.kind === "Guard") return { ...o, at: point(o.at), facing: o.facing && face(o.facing) };
    return o;
  };
  switch (command.type) {
    case "Deploy":
      return { ...command, pos: point(command.pos), facing: command.facing && face(command.facing) };
    case "MoveGeneral":
      return { ...command, to: point(command.to) };
    case "Order":
      return { ...command, order: order(command.order) };
    case "Drill": {
      const d = command.drill;
      if (!d) return command;
      const line = d.when.across;
      return { ...command, drill: { ...d, then: d.then && order(d.then), when: {
        ...d.when, across: line && [point(line[0]), point(line[1])],
      } } };
    }
    case "Direct": {
      const d = command.directive;
      return { ...command, directive: {
        ...d, at: point(d.at), facing: face(d.facing),
        limit: d.limit && { from: point(d.limit.from), to: point(d.limit.to) },
        trigger: d.trigger?.kind === "EnemyNear" ? { ...d.trigger, at: point(d.trigger.at) } : d.trigger,
      } };
    }
    default: return command;
  }
}

// Only mutate newly allocated viewer copies, never WarSim's state. The field
// names come from the binding, so changing column order does not change the view.
export function turnTable({ info, unitFields, contactFields, courierFields, leaderFields }: Ready) {
  const map = info.map;
  map.heights.reverse();
  map.terrain.reverse();
  for (const report of info.briefing ?? []) Object.assign(report, turnPoint(map, report));
  for (const side of info.sides) {
    const { min, max } = side.deploy_zone;
    side.deploy_zone = { min: turnPoint(map, max), max: turnPoint(map, min) };
  }
  function rotation(fields: string[]) {
    const columns = fields.flatMap((name, i) => {
      if (["x", "ox", "ax"].includes(name)) return [{ i, end: map.width }];
      if (["y", "oy", "ay"].includes(name)) return [{ i, end: map.height }];
      return ["fx", "fy", "ofx", "ofy"].includes(name) ? [{ i, end: 0 }] : [];
    });
    return (rows: Float32Array) => {
      for (let j = 0; j < rows.length; j += fields.length) {
        for (const { i, end } of columns) rows[j+i] = end - rows[j+i];
      }
    };
  }
  const units = rotation(unitFields), contacts = rotation(contactFields);
  const leaders = rotation(leaderFields), couriers = rotation(courierFields);
  const generals = rotation(["x", "y", "visible"]);
  return {
    frame(f: Frame) {
      units(f.units);
      contacts(f.contacts);
      leaders(f.leaders);
      couriers(f.couriers);
      generals(f.generals);
      f.fog?.reverse();
    },
    command: (cmd: Command) => turnCommand(map, cmd),
  };
}
