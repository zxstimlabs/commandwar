/** WarSim steps in whole seconds. Playback controls only wall-clock pacing. */
export const SPEEDS = [.5, 1, 4, 20, 120] as const;
export const FRAME_MS = 50;

/** At low speeds the worker publishes many snapshots of the same tick.
 * Interpolate across the full tick, then across worker frames once several
 * simulated seconds can elapse between snapshots. */
export function motionProgress(rate: number, fraction: number, elapsedMs: number, paused: boolean) {
  if (rate * FRAME_MS >= 1000) return paused ? 1 : Math.min(1, elapsedMs / FRAME_MS);
  return Math.min(1, fraction + (paused ? 0 : elapsedMs * rate / 1000));
}
