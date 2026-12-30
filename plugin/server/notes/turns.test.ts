import assert from "node:assert/strict";
import { test, type TestContext } from "node:test";
import type { PluginServerContext } from "@getpaseo/plugin/server";
import type { Status } from "../../shared/notes.ts";
import { FakePaseo } from "./testing.ts";
import { lastStatus, noteTurns } from "./turns.ts";

type Handler = (payload: object, context: object) => Promise<void>;

const TURN = "turn-2";
const call = (input: object, changes: object = {}, turnId: string | null = TURN) => ({
  turnId,
  item: { type: "tool_call", name: "mcp__paseo__set_status", status: "completed", detail: { type: "unknown", input: { summary: "x", ...input } }, ...changes },
});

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

function turnsOf(paseo: FakePaseo, agent: object = { id: "a", background: false }) {
  const hooks = new Map<string, Handler>();
  const addHook = (name: string, handler: Handler) => {
    hooks.set(name, handler);
    return () => hooks.delete(name);
  };
  const stop = noteTurns({ addHook } as unknown as PluginServerContext);
  const run = (name: string) => (turnId = TURN) => hooks.get(name)!({ agent, turnId }, { paseo: paseo.api });
  return { hooks, stop, start: run("agent.turn.before"), end: run("agent.turn.after") };
}

function endedTurn({ notes: { turn } }: FakePaseo) {
  assert.equal(turn?.phase, "ended");
  const { status, has_running_subagent } = turn as Extract<typeof turn, { phase: "ended" }>;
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

test("hidden helpers are left alone, and nothing is noted once the plugin stops", async () => {
  const paseo = new FakePaseo();
  const turns = turnsOf(paseo, { id: "a", background: true });
  await turns.start();
  await turns.end();
  assert.equal(paseo.notes.turn, null);
  turns.stop();
  assert.equal(turns.hooks.size, 0);
});
