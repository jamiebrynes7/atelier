import assert from "node:assert/strict";
import { test } from "node:test";
import { fittedIn, placedAt } from "./place.ts";

const MENU = { width: 200, height: 100 };
const SCREEN = { width: 1000, height: 600 };

test("a menu opens at the pointer and stays inside the screen", () => {
  const cases: [[number, number], [number, number]][] = [
    [[50, 60], [50, 60]],
    [[990, 60], [792, 60]],
    [[50, 590], [50, 490]],
    [[0, 0], [8, 8]],
  ];
  for (const [[x, y], [left, top]] of cases) assert.deepEqual(placedAt({ x, y }, MENU, SCREEN), { left, top });
  assert.deepEqual(placedAt({ x: 90, y: 50 }, MENU, { width: 150, height: 90 }), { left: 8, top: 8 });
});

test("a menu is never taller than the screen", () => {
  assert.deepEqual(fittedIn(SCREEN, MENU), MENU);
  const long = fittedIn(SCREEN, { width: 200, height: 2000 });
  assert.deepEqual(long, { width: 200, height: 584 });
  assert.deepEqual(placedAt({ x: 50, y: 60 }, long, SCREEN), { left: 50, top: 8 });
});
