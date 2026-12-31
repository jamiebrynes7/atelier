import assert from "node:assert/strict";
import { test } from "node:test";
import { ago, NOW } from "../../shared/testing.ts";
import { ageOf } from "./age.ts";

test("an age has one unit, and a clock that is behind shows no negative one", () => {
  const minutes: [number, string][] = [[-5, "now"], [0.9, "now"], [1, "1m"], [59.9, "59m"], [60, "1h"], [1439, "23h"], [1440, "1d"], [14400, "10d"]];
  for (const [count, shown] of minutes) assert.equal(ageOf(ago(count * 60_000), NOW), shown);
  assert.equal(ageOf(ago(120_000).replace("Z", "123456Z"), NOW), "2m");
});
