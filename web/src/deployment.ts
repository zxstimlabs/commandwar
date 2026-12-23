import type { Vec2 } from "./generated/Vec2";
import type { Footprint } from "./formation";

/** Player placements are acknowledged by the next matching simulation picture.
 * Until then the pack's AI starting coordinates must never appear on the table. */
export class Deployment {
  readonly waiting = new Set<number>();
  private readonly pending = new Map<number, Vec2>();

  constructor(count: number) {
    for (let i = 0; i < count; i++) this.waiting.add(i);
  }

  place(slot: number, pos: Vec2) {
    if (this.waiting.has(slot)) this.pending.set(slot, pos);
  }

  confirm(position: (slot: number) => Vec2) {
    for (const [slot, to] of this.pending) {
      const p = position(slot);
      if (Math.hypot(p.x - to.x, p.y - to.y) > .05) continue;
      this.pending.delete(slot);
      this.waiting.delete(slot);
    }
  }

  lift(slot: number) {
    this.pending.delete(slot);
    this.waiting.add(slot);
  }

  /** A partly deployed card selects the remainder. Never mix field and tray. */
  pick(slots: number[]) {
    const unplaced = slots.filter(i => this.waiting.has(i));
    return unplaced.length ? unplaced : slots;
  }
}

/** A tap places the selected troops side by side about the pointer. */
export function centredRank(at: Vec2, units: Footprint[]) {
  const half = (units.reduce((sum, u) => sum + u.width, 0) + 12 * (units.length - 1)) / 2;
  return { start: { x: at.x - half, y: at.y }, end: { x: at.x + half, y: at.y } };
}
