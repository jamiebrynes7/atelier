import assert from "node:assert/strict";
import { test } from "node:test";
import { NO_NOTES } from "../../shared/notes.ts";
import type { Overview } from "../../shared/studios.ts";
import { ago, NOW } from "../../shared/testing.ts";
import { NO_TITLES } from "../../shared/titles.ts";
import type { ListedAgent } from "../agents.ts";
import { grouped, type KnownStudio } from "../grouping.ts";
import { needsIn } from "../needs.ts";
import { agent } from "../testing.ts";
import { turnFor } from "./asking.ts";
import { ordered } from "./order.ts";
import { subjectOf, type Ticket, workerOf } from "./subject.ts";

const WORK = "/work";
const lease = (id: string, thread = "thread") => ({ thread, ticket: { id, title: `Ticket ${id}` }, workstream: null });
const run = (ticket: string, number = "01", stage: "working" | "accepted" = "working") => ({
  id: `${ticket}-${number}`,
  ticket: { id: ticket, title: `Ticket ${ticket}` },
  workstream: null,
  thread: "thread",
  worker: `${ticket}-${number}`,
  repository: "site",
  host: "local",
  stage,
});

function studio(overview: Partial<Overview> | null, isPending = false): KnownStudio {
  const known = overview && { workstreams: [], leases: [], runs: [], inbox_drafts: 0, ...overview };
  return { studio: { directory: WORK, name: "work" }, overview: known, isPending, titles: { ...NO_TITLES, tickets: { "t-old": "Old one" } } };
}

function beside(id: string | null, agents: ListedAgent[], studios: KnownStudio[], isAnswered = true) {
  return subjectOf(agents.find(({ ref }) => ref.id === id) ?? null, grouped(agents, studios, NOW), isAnswered);
}

function ticketsBeside(agents: ListedAgent[], overview: Partial<Overview>): Ticket[] {
  const subject = beside("thread", [agent("thread"), ...agents], [studio(overview)]);
  assert.equal(subject.kind, "thread");
  return (subject.kind === "thread" && subject.tickets) || [];
}

const working = (id: string, changes: Partial<ListedAgent> = {}) => agent(id, {}, { status: "running", ...changes });
const failed = { status: "error" } as const;
const asking = { question: { text: "Which one?", since: ago(60_000) } };

test("each chat shows what the spec's table says", () => {
  const thread = agent("thread", { studio: WORK }, { title: "Epics and ids" });
  const worker = working("t-1-01", { labels: { studio: WORK, run: "t-1-01", ticket: "t-1" } });
  const replaced = agent("old", { studio: WORK, run: "t-old-01", ticket: "t-old" });
  const elsewhere = agent("far", { studio: "/another/host", run: "t-9-01", ticket: "t-9" });
  const agents = [thread, worker, replaced, elsewhere, agent("other")];
  const known = [studio({ leases: [lease("t-1"), lease("t-2"), lease("t-3", "someone")], runs: [run("t-1")] })];
  const shown = (id: string) => {
    const subject = beside(id, agents, known);
    if (subject.kind === "thread") return [subject.title, subject.tickets?.map((ticket) => ticket.title)];
    return subject.kind === "worker" ? subject.ticket.title : subject.kind;
  };
  assert.deepEqual(shown("thread"), ["Epics and ids", ["Ticket t-1", "Ticket t-2"]]);
  assert.equal(shown("t-1-01"), "Ticket t-1");
  assert.equal(shown("old"), "Old one");
  assert.equal(shown("far"), "none");
  assert.equal(shown("other"), "none");
  const idle = beside("thread", [thread], [studio({})]);
  assert.deepEqual(idle, { kind: "thread", id: "thread", title: "Epics and ids", tickets: [], signs: JSON.stringify([[WORK, []]]) });
});

test("a thread that isn't listed, such as an archived one, still shows its tickets", () => {
  const unlisted = agent("thread", { studio: WORK }, { title: "Epics and ids" });
  const shown = (chat: ListedAgent, overview: Partial<Overview>) => {
    const subject = subjectOf(chat, grouped([], [studio(overview)], NOW), true);
    return subject.kind === "thread" ? [subject.title, subject.tickets?.map(({ id }) => id)] : subject.kind;
  };
  assert.deepEqual(shown(unlisted, { leases: [lease("t-1")] }), ["Epics and ids", ["t-1"]]);
  assert.deepEqual(shown(unlisted, {}), ["Epics and ids", []]);
  assert.deepEqual(shown(agent("thread", {}, { title: "" }), { leases: [lease("t-1")] }), ["Ticket t-1", ["t-1"]]);
  assert.deepEqual(shown(agent("thread", { workstream: "w-1" }, { title: "Epics" }), { workstreams: [{ id: "w-1", title: "Ids" }] }), ["Epics", []]);
  assert.equal(shown(agent("far", { studio: "/another/host" }), {}), "none");
});

test("nothing is claimed before the studios have answered", () => {
  const thread = agent("thread", { studio: WORK });
  assert.equal(beside("other", [agent("other")], [], false).kind, "pending");
  assert.equal(beside("other", [agent("other")], [studio(null, true)]).kind, "pending");
  assert.equal(beside("other", [agent("other")], [studio(null)]).kind, "pending");
  assert.equal(beside(null, [], [], false).kind, "pending");
  assert.equal(beside(null, [], []).kind, "none");
  const unknown = beside("thread", [thread], [studio(null, true)]);
  assert.equal(unknown.kind === "thread" && unknown.tickets, null);
});

test("a ticket has the dot of its most urgent run, and grey without one", () => {
  const dots = (first: Partial<ListedAgent>, second: Partial<ListedAgent>, stage?: "accepted") => {
    const runs = [run("t-1", "01", stage), run("t-1", "02", stage)];
    return ticketsBeside([working("t-1-01", first), working("t-1-02", second)], { leases: [lease("t-1")], runs })[0]?.dot;
  };
  assert.equal(dots({}, failed), "failed");
  assert.equal(dots(asking, failed), "failed");
  assert.equal(dots({}, asking), "needs you");
  assert.equal(dots({ status: "idle" }, {}), "running");
  assert.equal(dots({ status: "idle" }, { status: "idle" }, "accepted"), "accepted");
  assert.equal(ticketsBeside([], { leases: [lease("t-1")] })[0]?.dot, "idle");
  assert.equal(ticketsBeside([], { leases: [lease("t-1")], runs: [run("t-1")] })[0]?.dot, "idle");
});

test("a ticket that needs the user says what its row in the sidebar says", () => {
  const noted = { notes: { ...NO_NOTES, request: { ask: "Review it", requested_at: ago(1000) } } };
  const stopped = { status: "idle" as const, notes: { ...NO_NOTES, turn: { phase: "ended" as const, ended_at: ago(60_000), has_running_subagent: false, status: null } } };
  for (const changes of [asking, noted, failed, stopped]) {
    const agents = [agent("thread"), working("t-1-01", changes)];
    const groups = grouped(agents, [studio({ leases: [lease("t-1")], runs: [run("t-1")] })], NOW);
    const subject = subjectOf(agents[0]!, groups, true);
    const need = subject.kind === "thread" && subject.tickets?.[0]?.need;
    assert.ok(need);
    assert.deepEqual([need.text], needsIn(groups).map(({ text }) => text));
  }
});

test("tickets are listed failed first, then needing the user, then oldest first", () => {
  const ids = ["t-1", "t-2", "t-3", "t-4"];
  const agents = [working("t-1-01"), working("t-2-01", asking), working("t-3-01", failed)];
  const tickets = ticketsBeside(agents, { leases: ids.map((id) => lease(id)), runs: ids.slice(0, 3).map((id) => run(id)) });
  const idsOf = (listed: Ticket[]) => listed.map(({ id }) => id);
  assert.deepEqual(idsOf(ordered(tickets, null)), ["t-3", "t-2", "t-1", "t-4"]);
  assert.deepEqual(idsOf(ordered(tickets, ["t-1", "gone", "t-2", "t-3"])), ["t-1", "t-2", "t-3", "t-4"]);
});

test("a ticket gives a sign when its runs or their workers change, and none as time passes", () => {
  const signs = (changes: Partial<ListedAgent>, stage?: "accepted") => ticketsBeside([working("t-1-01", changes)], { leases: [lease("t-1")], runs: [run("t-1", "01", stage)] })[0]?.signs;
  const before = signs({});
  assert.equal(signs({}), before);
  assert.equal(signs({ title: "Another", backgroundWork: { count: 3 } }), before);
  for (const changes of [{ status: "idle" } as const, asking, { notes: { ...NO_NOTES, report: { reported_at: ago(0) } } }]) assert.notEqual(signs(changes), before);
  assert.notEqual(signs({}, "accepted"), before);
});

test("the worker of a run is found by its record or its label", () => {
  const agents = [working("t-1-01"), agent("old", { studio: WORK, run: "t-0-01" })];
  const groups = grouped(agents, [studio({ runs: [run("t-1")] })], NOW);
  assert.deepEqual(["t-1-01", "t-0-01", "t-5-01"].map((id) => workerOf(id, agents, groups)), ["t-1-01", "old", null]);
});

test("closing a thread's last ticket is a change even while another studio was never read", () => {
  const unread = { ...studio(null), studio: { directory: "/unread", name: "unread" } };
  const signsWith = (studios: KnownStudio[]) => {
    const subject = beside("thread", [agent("thread", { studio: WORK, workstream: "epics" })], studios);
    assert.equal(subject.kind, "thread");
    return subject.kind === "thread" ? subject.signs : null;
  };
  const before = signsWith([studio({ leases: [lease("t-1")] }), unread]);
  const after = signsWith([studio({}), unread]);
  assert.equal(turnFor(before, after, { isVisible: true, isFirstRead: false }).asksNow, true);
  assert.equal(signsWith([studio(null), unread]), null);
});
