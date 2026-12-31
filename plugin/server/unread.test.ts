import assert from "node:assert/strict";
import { writeFile } from "node:fs/promises";
import { test, type TestContext } from "node:test";
import contract from "../contract.json" with { type: "json" };
import { metadataOf } from "../shared/notes.ts";
import type { Overview } from "../shared/studios.ts";
import { call, FakePaseo, TURN, turnsOf } from "./notes/testing.ts";
import { FakeStudio } from "./studios/testing.ts";
import { clearUnlessNeeded } from "./unread.ts";

const AT = "2026-12-30T10:00:00.000Z";
const EMPTY: Overview = { workstreams: [], leases: [], runs: [], inbox_drafts: 0 };
const TICKET = { id: "t-1", title: "Import" };
const LEASE = { thread: "a", ticket: TICKET, workstream: null };
const RUN = { id: "t-1-01", ticket: TICKET, workstream: null, thread: "a", worker: "b", repository: "site", host: "local", stage: "working" } as const;

const WORKER = { [contract.label]: contract.workers[0]!.value, "atelier.run": "t-1-01" };
const THREAD = { "atelier.workstream": "w-imp" };

const SAYS_NOTHING = { turnId: TURN, item: { type: "assistant_message" } };
const REQUEST = metadataOf({ request: { ask: "Which one?", requested_at: AT } });
const REPORT = metadataOf({ report: { reported_at: AT } });
const QUESTION = { id: "p", provider: "claude", name: "AskUserQuestion", kind: "question", title: "Which one?" };
const BACKGROUND_WORK = { backgroundWork: { count: 1 } };

function paseoWith(labels: object, { metadata = {}, ...snapshot }: { metadata?: object; [field: string]: unknown } = {}, status?: object): FakePaseo {
  const paseo = new FakePaseo();
  paseo.snapshot = { labels, metadata, ...snapshot };
  paseo.entries = [SAYS_NOTHING, ...(status ? [call(status)] : [])];
  return paseo;
}

async function staysUnread(paseo: FakePaseo, outcome?: object): Promise<boolean> {
  await turnsOf(paseo, { whenRead: clearUnlessNeeded }).end(TURN, outcome);
  return paseo.isUnread;
}

async function studioWith(t: TestContext, overview: Partial<Overview>): Promise<FakeStudio> {
  const studio = await FakeStudio.create(t);
  await writeFile(studio.path(contract.studio), "");
  await studio.print({ ...EMPTY, ...overview });
  return studio;
}

function silenceErrors(t: TestContext) {
  return t.mock.method(console, "error", () => {}).mock;
}

test("a worker stays unread only if it needs the user, which takes no studio", async (t) => {
  const errors = silenceErrors(t);
  const cases: [string, FakePaseo, boolean][] = [
    ["with background work", paseoWith(WORKER, BACKGROUND_WORK), false],
    ["with a waiting_on", paseoWith(WORKER, {}, { waiting_on: "CI" }), false],
    ["that has reported", paseoWith(WORKER, { metadata: REPORT }), false],
    ["with an open request", paseoWith(WORKER, { metadata: REQUEST, ...BACKGROUND_WORK }), true],
    ["with an open question", paseoWith(WORKER, { pendingPermissions: [QUESTION], ...BACKGROUND_WORK }), true],
    ["that will show as stopped", paseoWith(WORKER), true],
  ];
  const withSubagent = paseoWith(WORKER);
  withSubagent.subagents = [{ status: "running" }];
  cases.push(["with a subagent", withSubagent, false]);
  for (const [name, paseo, expected] of cases) assert.equal(await staysUnread(paseo), expected, name);
  assert.equal(errors.callCount(), 0);
});

test("a thread is judged without its studio if what it holds makes no difference", async (t) => {
  const errors = silenceErrors(t);
  const studio = await studioWith(t, {});
  const cases: [string, FakePaseo, boolean][] = [
    ["with needs_user", paseoWith(THREAD, {}, { needs_user: "Pick a colour" }), true],
    ["with a waiting_on", paseoWith(THREAD, {}, { waiting_on: "CI" }), false],
    ["with background work", paseoWith(THREAD, BACKGROUND_WORK), false],
    ["with a studio's label only", paseoWith({ "atelier.studio": studio.root }, BACKGROUND_WORK), false],
  ];
  for (const [name, paseo, expected] of cases) assert.equal(await staysUnread(paseo), expected, name);
  assert.deepEqual(await studio.calls(), []);
  assert.equal(errors.callCount(), 0);
});

test("the studio is asked once for what a thread holds if the answer depends on it", async (t) => {
  const archivable = { archivable: true };
  const cases: [string, Partial<Overview>, object | undefined, boolean][] = [
    ["stopped", {}, undefined, true],
    ["stopped with a lease", { leases: [LEASE] }, undefined, true],
    ["with an active run", { leases: [LEASE], runs: [RUN] }, undefined, false],
    ["with an active run and no lease", { runs: [RUN] }, undefined, false],
    ["with the run of another thread", { runs: [{ ...RUN, thread: "c" }] }, undefined, true],
    ["finished", {}, archivable, false],
    ["finished with a lease", { leases: [LEASE] }, archivable, true],
    ["finished with a lease and an active run", { leases: [LEASE], runs: [RUN] }, archivable, false],
    ["finished, and another thread has a lease", { leases: [{ ...LEASE, thread: "c" }] }, archivable, false],
  ];
  const studio = await studioWith(t, {});
  for (const [name, overview, status, expected] of cases) {
    await studio.print({ ...EMPTY, ...overview });
    const labelled = paseoWith({ "atelier.studio": studio.root }, {}, status);
    assert.equal(await staysUnread(labelled), expected, `${name}, by its label`);
    const listed = paseoWith(THREAD, {}, status);
    listed.projects = [{ projectRootPath: studio.root, projectDisplayName: "work" }];
    assert.equal(await staysUnread(listed), expected, `${name}, by the projects`);
  }
  assert.equal((await studio.calls()).length, 2 * cases.length);
});

test("an agent that Atelier doesn't know is never touched", async () => {
  for (const labels of [{}, { "paseo.parent-agent-id": "b" }, { "atelier.repository": "site" }]) {
    assert.equal(await staysUnread(paseoWith(labels, { ...BACKGROUND_WORK, metadata: REPORT })), true);
  }
});

test("a failed agent stays unread, whatever it has in flight", async () => {
  const error = { kind: "failed", error: { message: "no such model" } };
  assert.equal(await staysUnread(paseoWith(WORKER, { metadata: REPORT }), error), true);
  assert.equal(await staysUnread(paseoWith(WORKER, { metadata: REPORT, status: "error" })), true);
  assert.equal(await staysUnread(paseoWith(WORKER, { metadata: REPORT, attentionReason: "error" })), true);
});

test("an agent stays unread if its turn, its subagents or itself can't be read", async (t) => {
  silenceErrors(t);
  const waiting = () => paseoWith(WORKER, BACKGROUND_WORK);
  const unreadable: Record<string, (paseo: FakePaseo) => void> = {
    turn: (paseo) => (paseo.entries = null),
    "turn's entries": (paseo) => (paseo.entries = [{ ...SAYS_NOTHING, turnId: "turn-1" }]),
    subagents: (paseo) => (paseo.subagents = null),
    agent: (paseo) => (paseo.snapshot = null),
  };
  for (const [name, breakIt] of Object.entries(unreadable)) {
    const paseo = waiting();
    breakIt(paseo);
    assert.equal(await staysUnread(paseo), true, name);
  }
  const withoutId = waiting();
  withoutId.entries = [{ ...SAYS_NOTHING, turnId: null }];
  await turnsOf(withoutId, { whenRead: clearUnlessNeeded }).end(null);
  assert.equal(withoutId.isUnread, true);
});

test("a thread stays unread if a studio can't be asked, and the log says why", async (t) => {
  const errors = silenceErrors(t);
  const finished = (labels: object) => paseoWith(labels, {}, { archivable: true });
  assert.equal(await staysUnread(finished(THREAD)), true);
  const studio = await studioWith(t, {});
  await studio.install('console.error("the settings are broken"); process.exit(1);');
  assert.equal(await staysUnread(finished({ "atelier.studio": studio.root })), true);
  assert.deepEqual(errors.calls.map(({ arguments: [, error] }) => (error as Error).message), [
    "this host has no studio to ask what the thread holds",
    "the settings are broken",
  ]);
});

test("nothing is cleared once a newer turn has started", async () => {
  const paseo = paseoWith(WORKER, BACKGROUND_WORK);
  const turns = turnsOf(paseo, {
    whenRead: async (turn) => {
      await turns.start("turn-3");
      await clearUnlessNeeded(turn);
    },
  });
  await turns.start();
  await turns.end();
  assert.equal(paseo.isUnread, true);
  assert.equal(await staysUnread(paseoWith(WORKER, { ...BACKGROUND_WORK, status: "running" })), true);
});

test("an error while clearing is only logged", async (t) => {
  const errors = silenceErrors(t);
  const paseo = paseoWith(WORKER, BACKGROUND_WORK);
  paseo.refusesClearing = true;
  assert.equal(await staysUnread(paseo), true);
  assert.equal(paseo.notes.turn?.phase, "ended");
  assert.equal(errors.callCount(), 1);
});
