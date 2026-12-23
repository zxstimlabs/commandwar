import type { Drill } from "./generated/Drill";
import type { Vec2 } from "./generated/Vec2";

export function commonForms(lists: number[][]) {
  return (lists[0] ?? []).filter(id => lists.every(forms => forms.includes(id)));
}

export function drillStatus(code: number) {
  return code === 1 ? "Drill armed" : code === 2 ? "Drill executed" : "";
}

/** A shared move or guard point is the centre of the requested formation.
 * Each block receives its own destination and reacts on its own sight. */
export function ordersAt(d: Drill, positions: Vec2[]) {
  const x = positions.reduce((sum, p) => sum + p.x, 0) / positions.length;
  const y = positions.reduce((sum, p) => sum + p.y, 0) / positions.length;
  return positions.map((p): Drill => {
    const shift = (target: Vec2) => ({ x: Math.round(target.x + p.x - x), y: Math.round(target.y + p.y - y) });
    if (d.then?.kind === "Move") return { ...d, then: { ...d.then, to: shift(d.then.to) } };
    if (d.then?.kind === "Guard") return { ...d, then: { ...d.then, at: shift(d.then.at) } };
    return d;
  });
}

export function destination(d?: Drill) {
  return d?.then?.kind === "Move" ? d.then.to : d?.then?.kind === "Guard" ? d.then.at : undefined;
}

/** Reopen the last shared instructions, recovering the centre of a group
 * destination from the individual copies sent to its members. */
export function sharedDrill(copies: (Drill | undefined)[]): Drill | undefined {
  const first = copies[0];
  if (!first) return;
  const key = (d: Drill) => JSON.stringify([d.when, d.form, d.then?.kind,
    d.then?.kind === "Guard" ? d.then.radius : undefined]);
  const signature = key(first);
  if (!copies.every(d => d && key(d) === signature)) return;
  const targets = copies.map(destination).filter((p): p is Vec2 => !!p);
  if (!targets.length) return first;
  const centre = {
    x: Math.round(targets.reduce((sum,p) => sum + p.x, 0) / targets.length),
    y: Math.round(targets.reduce((sum,p) => sum + p.y, 0) / targets.length),
  };
  if (first.then?.kind === "Guard") return { ...first, then: { ...first.then, at: centre } };
  if (first.then?.kind === "Move") return { ...first, then: { ...first.then, to: centre } };
}
