import assert from "node:assert/strict";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { finishedBy } from "./finished.ts";
import { FakeStudio } from "./testing.ts";

const { thread, printed } = contract.finished;

test("the finished tickets that the CLI prints are read, in one call", async (t) => {
  const studio = await FakeStudio.create(t);
  await studio.print(printed);
  assert.deepEqual(await finishedBy(studio.root, thread), { status: "read", value: printed });
  assert.deepEqual(await studio.calls(), [`thread finished ${thread} --json --studio ${studio.root}`]);
});

test("a CLI that fails gives its error", async (t) => {
  const studio = await FakeStudio.create(t);
  await studio.answer({ "thread finished": { fails: "atelier: the archive is broken" } });
  assert.deepEqual(await finishedBy(studio.root, thread), { status: "failed", error: "atelier: the archive is broken" });
  await studio.print({});
  assert.deepEqual(await finishedBy(studio.root, thread), { status: "failed", error: "atelier printed the finished tickets that can't be read" });
});
