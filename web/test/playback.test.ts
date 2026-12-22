import { expect, test } from "bun:test";
import { FRAME_MS, motionProgress, SPEEDS } from "../src/playback";

test("normal is real time and the testing preset can cover 90 battle minutes in 45 seconds", () => {
  expect(SPEEDS[1]).toBe(1);
  expect(90 * 60 / SPEEDS[4]).toBe(45);
});

test("motion progresses across repeated snapshots of the same tick", () => {
  for (const speed of SPEEDS.slice(0, 3)) {
    expect(motionProgress(speed, .3, 25, false)).toBeCloseTo(.3 + .025 * speed);
    expect(motionProgress(speed, .3, 500, true)).toBeCloseTo(.3);
    expect(motionProgress(speed, .99, 50, false)).toBe(1);
  }
});

test("accelerated playback blends whole frames without overshooting", () => {
  for (const speed of SPEEDS.slice(3)) {
    expect(motionProgress(speed, .7, FRAME_MS / 2, false)).toBeCloseTo(.5);
    expect(motionProgress(speed, .7, FRAME_MS * 2, false)).toBe(1);
    expect(motionProgress(speed, .7, 0, true)).toBe(1);
  }
});
