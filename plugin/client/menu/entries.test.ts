import assert from "node:assert/strict";
import { test } from "node:test";
import { NOW } from "../../shared/testing.ts";
import type { Job } from "../../shared/threads.ts";
import type { ListedAgent } from "../agents.ts";
import { grouped, type KnownStudio } from "../grouping.ts";
import { agent, FINISHED, IMPORTER, run, studio } from "../testing.ts";
import type { Threadless } from "../threadless.ts";
import { type Action, entriesFor, type Target } from "./entries.ts";

const THREAD = { studio: "/work" };
const IN_IMPORTER = { ...THREAD, workstream: IMPORTER.id };
const onThread = (id: string): Target => ({ kind: "thread", key: `host/${id}` });
const onSection = (workstream: string | null): Target => ({ kind: "section", directory: "/work", workstream });

interface Given {
  agents?: ListedAgent[];
  known?: KnownStudio;
  threadless?: Threadless[];
  busy?: Job["kind"];
}

function entries(target: Target, { agents = [], known = studio({}), threadless = [], busy }: Given) {
  return entriesFor(target, grouped(agents, [known], NOW), threadless, () => busy ?? null);
}

const labels = (...given: Parameters<typeof entries>) => entries(...given).map(({ label, action }) => (action ? label : `(${label})`));

const archived = (action: Action | null | undefined) => (action?.kind === "archive" ? action.threads.map(({ agent }) => agent.ref.id) : null);

test("a thread without unfinished runs is archived, and one in a turn is said to be interrupted", () => {
  for (const [changes, label] of [
    [{}, "Archive"],
    [FINISHED, "Archive"],
    [{ status: "running" }, "Interrupt and archive"],
  ] as const) {
    const [entry, ...others] = entries(onThread("a"), { agents: [agent("a", THREAD, changes)] });
    assert.deepEqual([entry?.label, archived(entry?.action), others], [label, ["a"], []]);
  }
});

test("a thread whose work only waits for its merge is archived", () => {
  const known = studio({ runs: [run("t-1", "a", "w", { stage: "accepted" })] });
  assert.deepEqual(labels(onThread("a"), { agents: [agent("a", THREAD)], known }), ["Archive"]);
});

test("a thread with unfinished runs is handed over or its work is stopped", () => {
  const known = studio({ runs: [run("t-1", "a", "w"), run("t-2", "a", null, { stage: "reported" }), run("t-3", "a", null, { stage: "accepted" })] });
  const agents = [agent("a", THREAD, { status: "running" })];
  const [handOver, stop] = entries(onThread("a"), { agents, known });
  assert.deepEqual([handOver?.label, stop?.label], ["Hand over", "Stop the work…"]);
  assert.deepEqual(handOver?.action, { kind: "start job", job: { kind: "hand over", directory: "/work", thread: "a" }, title: "Agent a" });
  assert.ok(stop?.action?.kind === "ask to stop");
  assert.deepEqual(stop.action.runs.map(({ title }) => title), ["Ticket t-1", "Ticket t-2"]);
});

test("a thread with work in two studios is offered what is done in one of them", () => {
  const other = { ...studio({ runs: [run("t-9", "a")] }), studio: { directory: "/other", name: "other" } };
  const known = studio({ leases: [{ thread: "a", ticket: { id: "t-1", title: "Ticket" }, workstream: null }] });
  const offered = (known: KnownStudio) => entriesFor(onThread("a"), grouped([agent("a", THREAD)], [known, other], NOW), [], () => null).map(({ action }) => action);
  const [handOver, stop] = offered(known);
  assert.deepEqual(handOver?.kind === "start job" && handOver.job.directory, "/other");
  assert.deepEqual(stop?.kind === "ask to stop" && [stop.directory, stop.runs.length], ["/other", 1]);
  const [, first] = offered(studio({ runs: [run("t-1", "a")] }));
  assert.deepEqual(first?.kind === "ask to stop" && [first.directory, first.runs.map(({ ticket }) => ticket)], ["/work", ["t-1"]]);
});

test("a thread whose runs have ended is offered nothing until its work is stopped", () => {
  const other = { ...studio({ runs: [run("t-9", "a")] }), studio: { directory: "/other", name: "other" } };
  for (const studios of [[studio({})], [studio({}), other]]) {
    const given = grouped([agent("a", THREAD)], studios, NOW);
    const offered = entriesFor(onThread("a"), given, [], (subject) => ("thread" in subject && subject.thread === "a" ? "stop" : null));
    assert.deepEqual(offered.map(({ label, action }) => [label, action]), [["Its work is being stopped…", null]]);
  }
});

test("a thread that is being handed over can't be handed over again", () => {
  const given = { agents: [agent("a", THREAD)], known: studio({ runs: [run("t-1", "a")] }) };
  assert.deepEqual(labels(onThread("a"), { ...given, busy: "hand over" }), ["(Being handed over…)"]);
});

test("a heading archives the finished threads under it and no others", () => {
  const agents = [
    agent("done", IN_IMPORTER, FINISHED),
    agent("also", IN_IMPORTER, FINISHED),
    agent("holds", IN_IMPORTER, FINISHED),
    agent("idle", IN_IMPORTER),
    agent("inbox", THREAD, FINISHED),
  ];
  const lease = { thread: "holds", ticket: { id: "t-1", title: "Ticket" }, workstream: IMPORTER.id };
  const given = { agents, known: studio({ leases: [lease] }) };
  const [entry] = entries(onSection(IMPORTER.id), given);
  assert.deepEqual([entry?.label, archived(entry?.action)], ["Archive 2 finished threads", ["done", "also"]]);
  assert.deepEqual(labels(onSection(null), given), ["Archive 1 finished thread"]);
  assert.deepEqual(labels(onSection(null), { ...given, agents: agents.slice(0, 4) }), ["(No finished threads)"]);
});

test("nothing is archived while it isn't known what the studio's threads hold", () => {
  const agents = [agent("a", THREAD, FINISHED)];
  for (const target of [onThread("a"), onSection(null)]) {
    assert.deepEqual(labels(target, { agents, known: studio(null, true) }), ["(Reading the studio…)"]);
    assert.deepEqual(labels(target, { agents, known: studio(null) }), ["(The studio can't be read)"]);
  }
});

test("a run without a thread gets a new one, and what is gone has no menu", () => {
  const target: Target = { kind: "threadless", directory: "/work", ticket: "t-1" };
  const threadless = [{ directory: "/work", ticket: "t-1", title: "Parse epics", workstream: null, worker: null, since: "" }];
  const [entry] = entries(target, { threadless });
  assert.equal(entry?.label, "Start a new thread");
  assert.deepEqual(entry?.action, { kind: "start job", job: { kind: "start thread", directory: "/work", ticket: "t-1" }, title: "Parse epics" });
  assert.deepEqual(labels(target, { threadless, busy: "start thread" }), ["(A new thread is being started…)"]);
  for (const gone of [target, onThread("a"), onSection("w-gone")]) assert.deepEqual(entries(gone, {}), []);
});
