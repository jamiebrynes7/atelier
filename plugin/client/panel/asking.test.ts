import assert from "node:assert/strict";
import { test } from "node:test";
import { turnFor } from "./asking.ts";

const shown = { isVisible: true, isFirstRead: false };
const hidden = { isVisible: false, isFirstRead: false };
const reading = { isVisible: true, isFirstRead: true };

test("a change is asked about once", () => {
  assert.deepEqual(turnFor("a", "a", shown), { asked: "a", asksNow: false });
  assert.deepEqual(turnFor("a", "b", shown), { asked: "b", asksNow: true });
  assert.deepEqual(turnFor("b", "b", shown), { asked: "b", asksNow: false });
});

test("signs that become known are no change", () => {
  assert.deepEqual(turnFor(null, null, shown), { asked: null, asksNow: false });
  assert.deepEqual(turnFor(null, "a", shown), { asked: "a", asksNow: false });
  assert.deepEqual(turnFor("a", null, shown), { asked: "a", asksNow: false });
});

test("a change during the first read is asked about after it", () => {
  assert.deepEqual(turnFor("a", "b", reading), { asked: "a", asksNow: false });
  assert.deepEqual(turnFor("a", "b", shown), { asked: "b", asksNow: true });
});

test("a change while the panel is hidden is asked about when it is shown, because a read from before may still run", () => {
  assert.deepEqual(turnFor("a", "b", hidden), { asked: "a", asksNow: false });
  assert.deepEqual(turnFor("a", "b", shown), { asked: "b", asksNow: true });
});
