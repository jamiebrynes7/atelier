import assert from "node:assert/strict";
import { test } from "node:test";
import { NO_NOTES, type Notes, type Status } from "../shared/notes.ts";
import type { Stage } from "../shared/studios.ts";
import type { ListedAgent } from "./agents.ts";
import { runStanding, type Standing, STOPPED_AFTER_MS, threadStanding } from "./standing.ts";
import { ago, agent, NOW } from "./testing.ts";

type Changes = Partial<Omit<ListedAgent, "notes">> & { notes?: Partial<Notes> };
type Expected = [Standing["state"], string?];

const LONG_AGO = ago(STOPPED_AFTER_MS);
const JUST_NOW = ago(STOPPED_AFTER_MS - 1);

const ended = (status: Status | null = null, ended_at = LONG_AGO, has_running_subagent = false): Pick<Notes, "turn"> => ({
  turn: { phase: "ended", ended_at, has_running_subagent, status },
});
const started: Pick<Notes, "turn"> = { turn: { phase: "started", started_at: LONG_AGO } };
const REQUEST: Pick<Notes, "request"> = { request: { ask: "Check the screen", requested_at: LONG_AGO } };
const REPORT: Pick<Notes, "report"> = { report: { reported_at: LONG_AGO } };
const FAILED = { status: "error", requiresAttention: true, attentionReason: "error" } as const;
const ASKING = { status: "running", question: { text: "Which one?", since: LONG_AGO } } as const;
const STOPPED: Expected = ["needs you", "Stopped without a request"];

const agentWith = ({ notes, ...changes }: Changes) => agent("a", {}, { ...changes, notes: { ...NO_NOTES, ...notes } });
const shown = ({ state, need }: Standing): Expected => (need ? [state, need.text] : [state]);
const thread = (changes: Changes, held: { holdsLease?: boolean; hasRuns?: boolean } = {}, now = NOW) =>
  shown(threadStanding(agentWith(changes), { title: "Import", holdsLease: false, hasRuns: false, ...held }, now));
const run = (changes: Changes, stage: Stage | null = "working") => shown(runStanding(agentWith(changes), { title: "Import", stage }, NOW));

function check(cases: [string, Expected, Expected][]) {
  for (const [name, actual, expected] of cases) assert.deepEqual(actual, expected, name);
}

test("a failed agent is always red, and shows its question or request if it has one", () => {
  check([
    ["a thread", thread({ ...FAILED, notes: ended() }), ["failed", "Import failed"]],
    ["a run", run({ ...FAILED, notes: ended() }), ["failed", "Import failed"]],
    ["one without notes", thread(FAILED), ["failed", "Import failed"]],
    ["once its chat was opened", run({ status: "error" }), ["failed", "Import failed"]],
    ["after a restart of the daemon", run({ ...FAILED, status: "closed" }), ["failed", "Import failed"]],
    ["with an open question", thread({ ...FAILED, question: ASKING.question }), ["failed", "Which one?"]],
    ["with an open request", run({ ...FAILED, notes: { ...ended(), ...REQUEST } }), ["failed", "Check the screen"]],
    ["with work in flight", thread({ ...FAILED, status: "idle", backgroundWork: { count: 1 } }, { hasRuns: true }), ["failed", "Import failed"]],
    ["whose ticket is accepted", run(FAILED, "accepted"), ["failed", "Import failed"]],
    ["that runs again", thread({ ...FAILED, status: "running" }), ["running"]],
  ]);
});

test("a question or permission in Paseo needs the user until it is answered", () => {
  check([
    ["a thread", thread(ASKING), ["needs you", "Which one?"]],
    ["a run", run(ASKING), ["needs you", "Which one?"]],
    ["a run that has a request too", run({ ...ASKING, notes: REQUEST }), ["needs you", "Which one?"]],
    ["once answered", thread({ ...ASKING, question: null }), ["running"]],
  ]);
});

test("an open request of a worker needs the user, also while the worker runs", () => {
  check([
    ["idle", run({ notes: { ...ended(), ...REQUEST } }), ["needs you", "Check the screen"]],
    ["running", run({ status: "running", notes: REQUEST }), ["needs you", "Check the screen"]],
    ["asked after a report", run({ notes: { ...ended(), ...REQUEST, ...REPORT } }, "reported"), ["needs you", "Check the screen"]],
    ["on a thread", thread({ status: "running", notes: REQUEST }), ["running"]],
  ]);
});

test("a thread's needs_user counts until its next turn, and a worker's doesn't", () => {
  const notes = ended({ kind: "needs_user", text: "Pick a colour" }, JUST_NOW);
  check([
    ["a thread", thread({ notes }), ["needs you", "Pick a colour"]],
    ["a thread with runs", thread({ notes }, { hasRuns: true }), ["needs you", "Pick a colour"]],
    ["a thread that runs again", thread({ status: "running", notes }), ["running"]],
    ["a worker", run({ notes: ended({ kind: "needs_user", text: "Pick a colour" }) }), STOPPED],
    ["a waiting_on that mentions the user", thread({ notes: ended({ kind: "waiting_on", text: "the user, to merge" }) }), ["waiting"]],
  ]);
});

test("an agent that is idle for 30 seconds without a reason has stopped", () => {
  check([
    ["a thread", thread({ notes: ended() }), STOPPED],
    ["a run", run({ notes: ended() }), STOPPED],
    ["after a restart of the daemon", thread({ status: "closed", notes: ended() }), STOPPED],
    ["cut off by a restart", run({ status: "closed", notes: started }), STOPPED],
    ["for less than 30 seconds", thread({ notes: ended(null, JUST_NOW) }), ["idle"]],
    ["whose turn ended but isn't noted yet", thread({ notes: started }), ["idle"]],
    ["that has ended no turn under this plugin", thread({}), ["idle"]],
    ["that is closed and has no notes", run({ status: "closed" }), ["idle"]],
    ["that is starting", thread({ status: "initializing", notes: ended() }), ["idle"]],
    ["that runs again", run({ status: "running", notes: ended() }), ["running"]],
  ]);
});

test("an idle agent with something in flight waits", () => {
  const withSubagent = ended(null, LONG_AGO, true);
  check([
    ["a thread with an active run", thread({ notes: ended() }, { hasRuns: true, holdsLease: true }), ["waiting"]],
    ["a thread with background work", thread({ backgroundWork: { count: 1 }, notes: ended() }), ["waiting"]],
    ["a worker with background work", run({ backgroundWork: { count: 1 }, notes: ended() }), ["waiting"]],
    ["a thread with a subagent", thread({ notes: withSubagent }), ["waiting"]],
    ["a worker with a subagent", run({ notes: withSubagent }), ["waiting"]],
    ["a subagent that a restart ended", thread({ status: "closed", notes: withSubagent }), STOPPED],
    ["a thread with a waiting_on", thread({ notes: ended({ kind: "waiting_on", text: "CI" }) }), ["waiting"]],
    ["a worker with a waiting_on", run({ notes: ended({ kind: "waiting_on", text: "CI" }) }), ["waiting"]],
    ["a worker whose report the plugin accepted", run({ notes: { ...ended(), ...REPORT } }), ["waiting"]],
    ["a worker whose report the CLI saved", run({ notes: ended() }, "reported"), ["waiting"]],
    ["a worker whose stage isn't known", run({ notes: ended() }, null), STOPPED],
  ]);
});

test("a run of an accepted ticket is green while its worker rests", () => {
  check([
    ["idle", run({ notes: { ...ended(), ...REPORT } }, "accepted"), ["accepted"]],
    ["with background work", run({ backgroundWork: { count: 1 } }, "accepted"), ["accepted"]],
    ["running", run({ status: "running" }, "accepted"), ["running"]],
  ]);
});

test("a finished thread is idle, unless it still holds a lease", () => {
  const notes = ended({ kind: "archivable" });
  check([
    ["without a lease", thread({ notes }), ["idle"]],
    ["without a lease, but with background work", thread({ backgroundWork: { count: 1 }, notes }), ["idle"]],
    ["with a lease", thread({ notes }, { holdsLease: true }), STOPPED],
    ["with a lease and a run", thread({ notes }, { holdsLease: true, hasRuns: true }), ["waiting"]],
    ["that runs again", thread({ status: "running", notes }), ["running"]],
    ["a worker", run({ notes }), STOPPED],
  ]);
});

test("the wait starts with the question, the request or the end of the turn", () => {
  const [asked, requested, turnEnd] = [ago(60_000), ago(120_000), ago(180_000)];
  const since = (standing: Standing) => standing.need?.since;
  const all = { ...ended({ kind: "needs_user", text: "x" }, turnEnd), request: { ask: "x", requested_at: requested } };
  const facts = { title: "Import", stage: null, holdsLease: false, hasRuns: false };
  assert.equal(since(runStanding(agentWith({ status: "running", question: { text: "x", since: asked }, notes: all }), facts, NOW)), asked);
  assert.equal(since(runStanding(agentWith({ notes: all }), facts, NOW)), requested);
  assert.equal(since(threadStanding(agentWith({ notes: all }), facts, NOW)), turnEnd);
  assert.equal(since(threadStanding(agentWith({ ...FAILED, notes: all }), facts, NOW)), turnEnd);
  assert.equal(since(threadStanding(agentWith({ ...FAILED, createdAt: turnEnd }), facts, NOW)), turnEnd);
});
