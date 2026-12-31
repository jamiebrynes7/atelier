import assert from "node:assert/strict";
import { test } from "node:test";
import contract from "../contract.json" with { type: "json" };
import { labelsIn, roleIn } from "./labels.ts";

test("the labels of the CLI are known by its names", () => {
  assert.deepEqual(labelsIn({ ...contract.labels, other: "x" }), {
    studio: "/work/studio",
    workstream: "w-3hq8",
    thread: "9a41f4ab-21ec-4eee-b0b1-63dd7261e336",
    ticket: "t-7k2m",
    run: "t-7k2m-01",
    repository: "site",
  });
});

test("a run makes an agent a worker, and a studio or workstream alone a thread", () => {
  assert.equal(roleIn(labelsIn(contract.labels)), "worker");
  assert.equal(roleIn({ studio: "/work" }), "thread");
  assert.equal(roleIn({ workstream: "w-1" }), "thread");
  assert.equal(roleIn({ ticket: "t-1" }), null);
});
