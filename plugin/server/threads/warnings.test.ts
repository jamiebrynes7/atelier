import assert from "node:assert/strict";
import { test } from "node:test";
import { metadataOf } from "../../shared/notes.ts";
import { FakeThreads, RUN } from "./testing.ts";

const REPORTED = metadataOf({ report: { reported_at: "2026-12-30T10:00:00Z" } });

async function messages(host: FakeThreads): Promise<string[]> {
  return (await host.warnings("wks")).map(({ message }) => message);
}

test("a workspace with a thread that has unfinished runs is warned about", async (t) => {
  const host = await FakeThreads.create(t);
  host.agents = [{ id: "other", workspaceId: "wks" }, { id: "a", title: "Epics and ids", workspaceId: "wks", labels: host.label }];
  const accepted = { ...RUN, id: "t-3-01", stage: "accepted" } as const;
  await host.answer({ overview: { runs: [RUN, { ...RUN, id: "t-2-01", stage: "reported" }, accepted] } });
  assert.deepEqual(await messages(host), ['The thread "Epics and ids" has 2 unfinished runs. A new thread will take over.']);
  await host.answer({ overview: { runs: [RUN] } });
  assert.deepEqual(await messages(host), ['The thread "Epics and ids" has 1 unfinished run. A new thread will take over.']);
  await host.answer({ overview: { runs: [accepted, { ...RUN, thread: "b" }] } });
  assert.deepEqual(await messages(host), []);
});

test("a worker is warned about until it has reported or its run has ended", async (t) => {
  const host = await FakeThreads.create(t);
  const worker = { id: "w", workspaceId: "wks", labels: { ...host.label, "atelier.run": RUN.id } };
  const warning = 'The worker on "Parse epics" has not reported yet, and archiving stops it.';
  host.agents = [worker];
  await host.answer({ overview: { runs: [RUN] } });
  assert.deepEqual(await messages(host), [warning]);
  host.agents = [{ ...worker, metadata: REPORTED }];
  assert.deepEqual(await messages(host), []);
  host.agents = [worker];
  for (const runs of [[{ ...RUN, stage: "reported" as const }], []]) {
    await host.answer({ overview: { runs } });
    assert.deepEqual(await messages(host), []);
  }
});

test("a studio that can't be asked hides no warning of another", async (t) => {
  const errors = t.mock.method(console, "error", () => {}).mock;
  const host = await FakeThreads.create(t);
  host.agents = [{ id: "a", title: "Epics and ids", workspaceId: "wks" }, { id: "b", workspaceId: "wks", labels: { "atelier.studio": "/broken" } }];
  await host.answer({ overview: { runs: [RUN] } });
  assert.deepEqual(await messages(host), ['The thread "Epics and ids" has 1 unfinished run. A new thread will take over.']);
  assert.equal(errors.callCount(), 1);
});

test("a labelled thread is warned about without the list of projects", async (t) => {
  t.mock.method(console, "error", () => {});
  const host = await FakeThreads.create(t);
  host.projectsFail = true;
  host.agents = [{ id: "a", title: "Epics and ids", workspaceId: "wks", labels: host.label }];
  await host.answer({ overview: { runs: [RUN] } });
  assert.equal((await messages(host)).length, 1);
});

test("an empty workspace asks nothing, and what can't be asked blocks nothing", async (t) => {
  const errors = t.mock.method(console, "error", () => {}).mock;
  const host = await FakeThreads.create(t);
  host.agents = [{ id: "a", workspaceId: "another" }];
  assert.deepEqual(await messages(host), []);
  assert.deepEqual(await host.studio.calls(), []);
  assert.equal(errors.callCount(), 0);

  host.agents = [{ id: "a", workspaceId: "wks", labels: host.label }];
  await host.answer({ overview: { fails: "broken" } });
  assert.deepEqual(await messages(host), []);
  host.listingFails = true;
  assert.deepEqual(await messages(host), []);
  assert.equal(errors.callCount(), 2);
});
