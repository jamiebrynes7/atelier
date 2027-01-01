import assert from "node:assert/strict";
import { test } from "node:test";
import type { Labels } from "../shared/labels.ts";
import { NO_NOTES } from "../shared/notes.ts";
import type { Overview } from "../shared/studios.ts";
import { ago, NOW } from "../shared/testing.ts";
import { NO_TITLES } from "../shared/titles.ts";
import type { ListedAgent } from "./agents.ts";
import { grouped, type KnownStudio, runsThat } from "./grouping.ts";
import { needsIn } from "./needs.ts";
import { agent } from "./testing.ts";

const IMPORTER = { id: "w-imp", title: "Importer" };
const FAILED = { status: "error" } as const;

const asks = (question: string, msAgo: number) => ({ status: "running", question: { text: question, since: ago(msAgo) } }) as const;
const requests = (ask: string, msAgo: number) => ({ notes: { ...NO_NOTES, request: { ask, requested_at: ago(msAgo) } } });
const thread = (id: string, changes: Partial<ListedAgent>, labels: Labels = {}) => agent(id, { studio: "/work", ...labels }, changes);
const lease = (holder: string, id: string) => ({ thread: holder, ticket: { id, title: `Ticket ${id}` }, workstream: IMPORTER.id });
const run = (id: string, holder: string | null, worker: string | null, workstream: string | null = IMPORTER.id) => ({
  id,
  ticket: { id, title: `Ticket ${id}` },
  workstream,
  thread: holder,
  worker,
  repository: "site",
  host: "local",
  stage: "working" as const,
});

function groupsOf(agents: ListedAgent[], overview: Partial<Overview> | null = {}, isPending = false) {
  const known: KnownStudio = {
    studio: { directory: "/work", name: "work" },
    overview: overview && { workstreams: [IMPORTER], leases: [], runs: [], inbox_drafts: 0, ...overview },
    isPending,
    titles: NO_TITLES,
  };
  return grouped(agents, [known], NOW);
}

function rows(...given: Parameters<typeof groupsOf>) {
  return needsIn(groupsOf(...given)).map(({ text, place }) => `${text} (${place})`);
}

test("errors come first, then who waits the longest", () => {
  const agents = [
    thread("a", asks("Second?", 2_000)),
    thread("b", asks("First?", 3_000)),
    thread("c", { ...FAILED, createdAt: ago(1_000) }),
    agent("w", {}, requests("Third", 1_000)),
    thread("d", { ...FAILED, createdAt: ago(5_000) }),
  ];
  assert.deepEqual(rows(agents, { runs: [run("t-1", null, "w")] }), [
    "Agent d failed (Inbox)",
    "Agent c failed (Inbox)",
    "First? (Inbox)",
    "Second? (Inbox)",
    "Third (Importer)",
  ]);
});

test("threads, their runs and runs without a thread have rows, each with the place it is listed in", () => {
  const agents = [
    thread("a", asks("From a thread?", 5_000), { workstream: IMPORTER.id }),
    agent("w1", {}, requests("From its run", 4_000)),
    agent("w2", {}, requests("From a loose run", 3_000)),
    agent("w3", {}, requests("From the inbox", 2_000)),
  ];
  const runs = [run("t-1", "a", "w1"), run("t-2", null, "w2"), run("t-3", null, "w3", null)];
  assert.deepEqual(rows(agents, { runs }), ["From a thread? (Importer)", "From its run (Importer)", "From a loose run (Importer)", "From the inbox (Inbox)"]);
});

test("other agents, and runs whose worker isn't listed, have no row", () => {
  const agents = [agent("other", {}, asks("Which one?", 1_000)), agent("broken", {}, FAILED)];
  assert.deepEqual(rows(agents, { runs: [run("t-1", null, "gone"), run("t-2", null, null)] }), []);
});

test("a worker on another host has a row", () => {
  const ref = { kind: "agent", key: "second/w", hostId: "second", id: "w" } as const;
  const agents = [thread("a", { status: "running" }), agent("w", {}, { ref, ...requests("Round up?", 1_000) })];
  const [row] = needsIn(groupsOf(agents, { leases: [lease("a", "t-1")], runs: [run("t-1", "a", "w")] }));
  assert.deepEqual([row?.text, row?.agent?.ref.hostId], ["Round up?", "second"]);
});

test("a thread's count tells which of its runs failed or need the user, and its own dot doesn't", () => {
  const agents = [agent("a", {}, { status: "running" }), agent("w1", {}, requests("x", 1)), agent("w2", {}, FAILED), agent("w3", {}, { status: "running" })];
  const runs = [run("t-1", "a", "w1"), run("t-2", "a", "w2"), run("t-3", "a", "w3")];
  const [holder] = groupsOf(agents, { leases: [lease("a", "t-1")], runs }).studios[0]!.workstreams[0]!.threads;
  assert.equal(holder!.state, "running");
  assert.deepEqual([runsThat("failed", holder!.runs), runsThat("needs you", holder!.runs)], [1, 1]);
});

test("whether a finished thread holds a lease comes from the query", () => {
  const notes = { ...NO_NOTES, turn: { phase: "ended", ended_at: ago(60_000), has_running_subagent: false, status: { kind: "archivable" } } } as const;
  const finished = thread("a", { notes });
  assert.deepEqual(rows([finished]), []);
  assert.deepEqual(rows([finished], { leases: [lease("a", "t-1")] }), ["Stopped without a request (Importer)"]);
});

test("a studio that hasn't answered yet has no rows, and one whose CLI fails has those that the labels give", () => {
  const worker = agent("w", { studio: "/work", run: "t-1-01", ticket: "t-1" }, FAILED);
  assert.deepEqual(rows([worker], null, true), []);
  assert.deepEqual(rows([worker], null), ["t-1 failed (Inbox)"]);
});

test("a run without a thread has a row with its place, next to the row of its worker", () => {
  const groups = groupsOf([agent("w", {}, requests("Which one?", 1_000))], { runs: [run("t-1", null, "w")] });
  const worker = groups.studios[0]!.workstreams[0]!.runs[0]!.agent;
  const threadless = { directory: "/work", ticket: "t-1", title: "Parse epics", workstream: IMPORTER.id, worker, since: ago(60_000) };
  const shown = needsIn(groups, [threadless]).map(({ text, place, state, agent }) => [text, place, state, agent?.ref.id]);
  assert.deepEqual(shown, [
    ["Parse epics has no thread", "Importer", "needs you", "w"],
    ["Which one?", "Importer", "needs you", "w"],
  ]);
});
