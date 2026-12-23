import { expect, test } from "bun:test";
import { commonForms, destination, ordersAt, sharedDrill } from "../src/drill-plan";
import type { Drill } from "../src/generated/Drill";

test("a group can only rehearse formations all its members know", () => {
  expect(commonForms([[1,4,2],[2,4],[4,3]])).toEqual([4]);
  expect(commonForms([[1],[3]])).toEqual([]);
  expect(commonForms([])).toEqual([]);
});

test("group drill destinations preserve spacing and share a single trigger line", () => {
  const at = { x: 900, y: 500 };
  const positions = [{ x: 100, y: 150 },{ x: 300, y: 250 }];
  const when: Drill["when"] = { sees: ["elephant"], across: [positions[0],positions[1]] };
  for (const then of [{ kind: "Guard", at, radius: 125 }, { kind: "Move", to: at }] as const) {
    const drafts = ordersAt({ form: 1, when, then }, positions);
    expect(drafts.map(destination)).toEqual([{ x: 800, y: 450 },{ x: 1000, y: 550 }]);
    expect(sharedDrill(drafts)).toEqual({ form: 1, when, then });
    expect(sharedDrill([drafts[0], undefined])).toBeUndefined();
    expect(drafts.map(d => d.when)).toEqual([when,when]);
  }
  expect(ordersAt({ form: 1, when }, positions).map(destination)).toEqual([undefined,undefined]);
});
