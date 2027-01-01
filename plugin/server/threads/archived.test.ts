import assert from "node:assert/strict";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { FakeThreads, LEASE } from "./testing.ts";

const HOLDING = { overview: { leases: [LEASE, { ...LEASE, thread: "b" }] } };
const IN_WORKSTREAM = { "atelier.workstream": "w-imp" };

test("an archived thread that holds a ticket has its studio reconciled, whatever its labels say", async (t) => {
  t.mock.method(console, "error", () => {});
  const places: (Record<string, string> | null)[] = [{ "atelier.studio": "/elsewhere" }, IN_WORKSTREAM, {}, null];
  for (const labels of places) {
    const host = await FakeThreads.create(t);
    await host.answer(HOLDING);
    await host.archived({ id: "a", labels: labels ?? host.label });
    assert.equal(await host.reconciles(), 1);
  }
});

test("workers, hidden agents, other agents and threads without a ticket start nothing", async (t) => {
  const host = await FakeThreads.create(t);
  await host.answer(HOLDING);
  await host.archived({ id: "a", labels: { ...host.label, "atelier.run": "t-1-01" } });
  await host.archived({ id: "a", labels: host.label, background: true });
  assert.deepEqual(await host.studio.calls(), []);
  await host.archived({ id: "other" });
  await host.archived({ id: "replaced", labels: host.label });
  assert.equal(await host.reconciles(), 0);
});

test("threads archived together are reconciled one at a time, and once more for those that came meanwhile", async (t) => {
  const host = await FakeThreads.create(t);
  await host.studio.install(`
    const fs = require("node:fs");
    const lock = ${JSON.stringify(host.studio.path("running"))};
    if (process.argv[2] === "overview") console.log(${JSON.stringify(JSON.stringify({ workstreams: [], runs: [], inbox_drafts: 0, leases: [LEASE] }))});
    else {
      fs.mkdirSync(lock);
      setTimeout(() => { fs.rmdirSync(lock); console.log(${JSON.stringify(JSON.stringify(contract.reconciled))}); }, 400);
    }`);
  const errors = t.mock.method(console, "error", () => {}).mock;
  const archive = () => host.archived({ id: "a", labels: host.label });
  await Promise.all([archive(), archive(), archive(), archive()]);
  assert.equal(await host.reconciles(), 2);
  assert.equal(errors.callCount(), 0);
});

test("what goes wrong is logged", async (t) => {
  const errors = t.mock.method(console, "error", () => {}).mock;
  const host = await FakeThreads.create(t);
  await host.answer({ ...HOLDING, reconciled: { fails: "not everything", prints: contract.reconciled } });
  await host.archived({ id: "a", labels: host.label });
  await host.answer({ overview: { fails: "broken" } });
  await host.archived({ id: "a", labels: host.label });
  assert.equal(errors.callCount(), 2);
  host.stop();
  assert.deepEqual(host.hooks, []);
});
