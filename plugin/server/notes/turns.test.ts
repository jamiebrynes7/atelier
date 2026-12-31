import assert from "node:assert/strict";
import { test, type TestContext } from "node:test";
import type { EndedTurn, Status } from "../../shared/notes.ts";
import { call, FakePaseo, TURN, turnsOf } from "./testing.ts";
import { lastStatus } from "./turns.ts";

test("a turn has the status of its last valid call", () => {
  const pick = call({ needs_user: "Pick a colour" });
  const cases: [string, Parameters<typeof lastStatus>[0], Status | null][] = [
    ["none", [{ turnId: TURN, item: { type: "assistant_message" } }], null],
    ["one that needs the user", [pick], { kind: "needs_user", text: "Pick a colour" }],
    ["one that waits", [call({ waiting_on: "you, to merge" })], { kind: "waiting_on", text: "you, to merge" }],
    ["one that is finished", [call({ archivable: true })], { kind: "archivable" }],
    ["the last of two", [call({ waiting_on: "CI" }), pick], { kind: "needs_user", text: "Pick a colour" }],
    ["a last one without fields", [pick, call({})], null],
    ["a refused one last", [pick, call({ archivable: true }, { status: "failed" })], { kind: "needs_user", text: "Pick a colour" }],
    ["an unreadable one last", [pick, call({ needs_user: 5 })], { kind: "needs_user", text: "Pick a colour" }],
    ["one with two fields last", [pick, call({ needs_user: "a", waiting_on: "b" })], { kind: "needs_user", text: "Pick a colour" }],
    ["a blank one last", [pick, call({ needs_user: " " })], { kind: "needs_user", text: "Pick a colour" }],
    ["one that is not archivable", [call({ needs_user: "a", archivable: false })], { kind: "needs_user", text: "a" }],
    ["another tool", [call({ needs_user: "a" }, { name: "mcp__other__set_status" })], null],
    ["one of an earlier turn", [call({ needs_user: "a" }, {}, "turn-1")], null],
    ["one of no turn", [call({ needs_user: "a" }, {}, null)], null],
  ];
  for (const [name, entries, expected] of cases) assert.deepEqual(lastStatus(entries, TURN), expected, name);
  assert.deepEqual(lastStatus([call({ needs_user: "a" }, {}, null)], null), null);
});

function endedTurn({ notes: { turn } }: FakePaseo) {
  assert.equal(turn?.phase, "ended");
  const { status, has_running_subagent } = turn as EndedTurn;
  return { status, has_running_subagent };
}

function silenceErrors(t: TestContext) {
  return t.mock.method(console, "error", () => {}).mock;
}

test("the status goes when the next turn starts, and is replaced when it ends", async () => {
  const paseo = new FakePaseo();
  const turns = turnsOf(paseo);
  paseo.entries = [call({ needs_user: "Pick a colour" })];
  await turns.end();
  assert.deepEqual(endedTurn(paseo), { status: { kind: "needs_user", text: "Pick a colour" }, has_running_subagent: false });
  await turns.start();
  assert.equal(paseo.notes.turn?.phase, "started");
  paseo.entries = [];
  await turns.end();
  assert.deepEqual(endedTurn(paseo).status, null);
});

test("a turn that ended before the newest one started is not noted after it", async () => {
  const paseo = new FakePaseo();
  const turns = turnsOf(paseo);
  await turns.start("turn-1");
  const endOfFirst = turns.end("turn-1");
  await turns.start("turn-2");
  await endOfFirst;
  assert.equal(paseo.notes.turn?.phase, "started");
  await turns.end("turn-2");
  assert.equal(paseo.notes.turn?.phase, "ended");
});

test("only a subagent that still runs counts", async () => {
  const paseo = new FakePaseo();
  const turns = turnsOf(paseo);
  for (const [statuses, expected] of [[["completed", "failed", "canceled"], false], [["completed", "running"], true]] as const) {
    paseo.subagents = statuses.map((status) => ({ status }));
    await turns.end();
    assert.equal(endedTurn(paseo).has_running_subagent, expected);
  }
});

test("a turn is noted without what can't be read, and the log says so", async (t) => {
  const errors = silenceErrors(t);
  const paseo = new FakePaseo();
  paseo.entries = null;
  paseo.subagents = [{ status: "running" }];
  await turnsOf(paseo).end();
  assert.deepEqual(endedTurn(paseo), { status: null, has_running_subagent: true });
  paseo.entries = [call({ waiting_on: "CI" })];
  paseo.subagents = null;
  await turnsOf(paseo).end();
  assert.deepEqual(endedTurn(paseo), { status: { kind: "waiting_on", text: "CI" }, has_running_subagent: false });
  assert.equal(errors.callCount(), 2);
});

test("a turn that spans several pages is read back to its last status or its start", async (t) => {
  const errors = silenceErrors(t);
  const pick = call({ needs_user: "Pick a colour" });
  const work = { turnId: TURN, item: { type: "assistant_message" } };
  const ofPlugin = { item: { type: "plugin" } };
  const before = [call({ waiting_on: "CI" }, {}, "turn-1")];
  const picked: Status = { kind: "needs_user", text: "Pick a colour" };
  const cases: [string, (object[] | null)[], Status | null][] = [
    ["on an older page", [[work], [pick, work], before], picked],
    ["before an entry without a turn", [[ofPlugin, work], [ofPlugin], [pick, work], before], picked],
    ["on the newest page, and the older one can't be read", [[pick], null], picked],
    ["cleared on the newest page", [[call({})], [pick]], null],
    ["only in the turn before, and the one before that can't be read", [[work], before, null], null],
  ];
  for (const [name, [newest, ...older], expected] of cases) {
    const paseo = new FakePaseo();
    paseo.entries = newest!;
    paseo.olderPages = older;
    await turnsOf(paseo).end();
    assert.deepEqual(endedTurn(paseo).status, expected, name);
  }
  assert.equal(errors.callCount(), 0);
});

test("hidden helpers are left alone, and nothing is noted once the plugin stops", async () => {
  const paseo = new FakePaseo();
  const turns = turnsOf(paseo, { agent: { id: "a", background: true } });
  await turns.start();
  await turns.end();
  assert.equal(paseo.notes.turn, null);
  turns.stop();
  assert.equal(turns.hooks.size, 0);
});
