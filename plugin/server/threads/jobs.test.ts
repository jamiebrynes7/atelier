import assert from "node:assert/strict";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { stopped } from "../../shared/threads.ts";
import { FakeThreads, LEASE, RUN } from "./testing.ts";

const REFUSED = "atelier: another command is replacing or stopping thread a";
const done = { status: "done" };
const failed = (reason: string) => ({ status: "failed", reason });

test("a handover runs the command of the CLI, and says why it failed", async (t) => {
  const host = await FakeThreads.create(t);
  const job = { kind: "hand over", directory: host.studio.root, thread: "a" } as const;
  await host.answer({ "thread replace": { replaced_by: "b" } });
  assert.deepEqual(await host.carryOut(job), done);
  assert.deepEqual(await host.studio.calls(), [`thread replace a --json --studio ${host.studio.root}`]);
  await host.answer({ "thread replace": { fails: REFUSED } });
  assert.deepEqual(await host.carryOut(job), failed(REFUSED));
});

test("a command that was killed is not said to have failed", async (t) => {
  const host = await FakeThreads.create(t);
  const killed = { fails: "interrupted", isKilled: true };
  await host.answer({ "thread replace": killed, "thread stop": killed });
  for (const kind of ["hand over", "stop"] as const) {
    assert.equal((await host.carryOut({ kind, directory: host.studio.root, thread: "a" })).status, "unknown");
  }
});

test("what was stopped is told, also if something could not be", async (t) => {
  const host = await FakeThreads.create(t);
  const job = { kind: "stop", directory: host.studio.root, thread: "a" } as const;
  const told = stopped.parse(contract.stopped);
  assert.equal(told.stopped[0]!.open_pull_request, contract.stopped.stopped[0]!.open_pull_request);
  await host.answer({ "thread stop": contract.stopped });
  assert.deepEqual(await host.carryOut(job), { status: "stopped", stopped: told, trouble: null });
  await host.answer({ "thread stop": { fails: "not every run", prints: contract.stopped } });
  assert.deepEqual(await host.carryOut(job), { status: "stopped", stopped: told, trouble: "not every run" });
  await host.answer({ "thread stop": { fails: REFUSED } });
  assert.deepEqual(await host.carryOut(job), failed(REFUSED));
});

test("a new thread is started by a reconcile, which says why if none was", async (t) => {
  const host = await FakeThreads.create(t);
  const start = () => host.carryOut({ kind: "start thread", directory: host.studio.root, ticket: "t-1" });
  const overview = { runs: [RUN], leases: [LEASE] };
  const replaced = { correction: "thread_replaced", thread: "a", replaced_by: "b", tickets: ["t-1"] };
  await host.answer({ overview, reconciled: { corrected: [{ correction: "landed", ticket: "t-2" }, replaced] } });
  assert.deepEqual(await start(), done);

  const { unchecked, failed: notCorrected, not_replaced } = contract.reconcile_troubles;
  const reasons: [object, string][] = [
    [{ not_replaced: [{ ...not_replaced, thread: "a" }] }, not_replaced.reason],
    [{ being_replaced: ["a"] }, "Another command is replacing or stopping the old thread"],
    [{ unchecked: [{ ...unchecked, tickets: ["t-1"] }] }, unchecked.reason],
    [{ failed: [{ ...notCorrected, ticket: "t-1" }] }, notCorrected.reason],
    [{}, "Paseo still has the thread that holds t-1"],
    [{ fails: "not everything", prints: { ...contract.reconciled, not_replaced: [{ thread: "a", reason: "no model" }] } }, "no model"],
    [{ fails: "the studio is broken" }, "the studio is broken"],
  ];
  for (const [reconciled, reason] of reasons) {
    await host.answer({ overview, reconciled });
    assert.deepEqual(await start(), failed(reason));
  }
  await host.answer({ overview: { runs: [{ ...RUN, worker: null }] } });
  assert.deepEqual(await start(), failed("The start of the worker on t-1 has not finished"));
  await host.answer({ overview: { runs: [{ ...RUN, thread: null }] } });
  assert.deepEqual(await start(), failed("No thread holds t-1, so a thread has to claim it"));
  await host.answer({ overview: {} });
  assert.deepEqual(await start(), done);
});

test("a job from before a restart is not waited for", async (t) => {
  const outcome = await (await FakeThreads.create(t)).outcomeOf({ id: "earlier" });
  assert.equal(outcome.status, "unknown");
});
