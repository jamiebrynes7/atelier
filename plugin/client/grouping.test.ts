import assert from "node:assert/strict";
import { test } from "node:test";
import type { Overview } from "../shared/studios.ts";
import { NO_TITLES, type Titles } from "../shared/titles.ts";
import type { Labels, ListedAgent } from "./agents.ts";
import { failedIn, grouped, type KnownStudio, type Section } from "./grouping.ts";

const EMPTY: Overview = { workstreams: [], leases: [], runs: [], inbox_drafts: 0 };
const IMPORTER = { id: "w-imp", title: "Importer" };
const BILLING = { id: "w-bill", title: "Billing" };
const WORK = "/work";
const HOME = "/home";

function agent(id: string, labels: Labels = {}, changes: Partial<ListedAgent> = {}): ListedAgent {
  const ref = { kind: "agent", key: `host/${id}`, hostId: "host", id } as const;
  const state = { status: "idle", attentionReason: null, requiresAttention: false, backgroundWork: { count: 0 } } as const;
  return { ref, title: `Agent ${id}`, provider: "claude", createdAt: "2026-12-30", labels, ...state, ...changes };
}

function studio(overview: Partial<Overview> | null, titles: Titles = NO_TITLES, directory = WORK): KnownStudio {
  const known = overview && { ...EMPTY, workstreams: [IMPORTER, BILLING], ...overview };
  return { studio: { directory, name: directory }, overview: known, titles };
}

const ticket = (id: string) => ({ id, title: `Ticket ${id}` });
const lease = (thread: string, workstream: string | null, id = "t-1") => ({ thread, ticket: ticket(id), workstream });
const run = (id: string, thread: string | null, worker: string | null, workstream: string | null = IMPORTER.id) => ({
  id,
  ticket: ticket(id),
  workstream,
  thread,
  worker,
  repository: "site",
  host: "local",
  stage: "working" as const,
});
const workerOf = (thread: string, id: string, workstream?: string): Labels => ({
  studio: WORK,
  thread,
  run: `${id}-01`,
  ticket: id,
  repository: "site",
  ...(workstream && { workstream }),
});

function shown(agents: ListedAgent[], studios: KnownStudio[]) {
  const { studios: groups, others } = grouped(agents, studios);
  const rows = ({ threads, runs }: Section) => [
    ...threads.map(({ title, runs }) => (runs.length > 0 ? { [title]: runs.map(({ title }) => title) } : title)),
    ...runs.map(({ title }) => `run: ${title}`),
  ];
  const sections = groups.map(({ workstreams, inbox }) => [...workstreams.map((section) => [section.title, ...rows(section)]), ["Inbox", ...rows(inbox)]]);
  return { sections: sections.flat(), others: others.map(({ ref }) => ref.id) };
}

test("a thread is placed by the first rule that applies", () => {
  const cases: [string, Labels, Overview["leases"], string | null][] = [
    ["the workstream of a ticket it holds", { studio: WORK, workstream: BILLING.id }, [lease("a", null), lease("a", IMPORTER.id)], "Importer"],
    ["the workstream of its label", { studio: WORK, workstream: BILLING.id }, [lease("a", null)], "Billing"],
    ["a workstream label without a studio", { workstream: BILLING.id }, [], "Billing"],
    ["an inbox ticket", {}, [lease("a", null)], "Inbox"],
    ["the studio label", { studio: WORK }, [], "Inbox"],
    ["a label of an unknown workstream", { studio: WORK, workstream: "w-gone" }, [], "Inbox"],
    ["only a label of an unknown workstream", { workstream: "w-gone" }, [], null],
    ["a label of an unknown studio", { studio: "/other", workstream: BILLING.id }, [], null],
    ["nothing", {}, [lease("b", IMPORTER.id)], null],
  ];
  for (const [rule, labels, leases, expected] of cases) {
    const { sections, others } = shown([agent("a", labels)], [studio({ leases })]);
    const holding = sections.filter((section) => section.length > 1).map(([title]) => title);
    assert.deepEqual([holding, others], expected === null ? [[], ["a"]] : [[expected], []], rule);
  }
});

test("a thread has its Paseo title, else that of a ticket it holds, else its provider", () => {
  const untitled = (id: string, labels: Labels = {}) => agent(id, labels, { title: null });
  const leases = [lease("a", null, "t-inbox"), lease("a", IMPORTER.id, "t-1"), lease("b", IMPORTER.id, "t-2")];
  const { sections } = shown([untitled("a"), agent("b"), untitled("c", { studio: WORK, workstream: IMPORTER.id })], [studio({ leases })]);
  assert.deepEqual(sections[0], ["Importer", "Ticket t-1", "Agent b", "claude"]);
});

test("runs are listed under whoever holds their ticket, wherever that thread is", () => {
  const leases = [lease("a", IMPORTER.id), lease("a", null, "t-2")];
  const runs = [run("t-1", "a", "w1"), run("t-2", "a", "w2", null)];
  const workers = [agent("w1", workerOf("z", "t-1", IMPORTER.id)), agent("w2", workerOf("a", "t-2"))];
  assert.deepEqual(shown([agent("a"), ...workers], [studio({ leases, runs })]), {
    sections: [["Importer", { "Agent a": ["Ticket t-1", "Ticket t-2"] }], ["Inbox"]],
    others: [],
  });
});

test("a run without a living thread is listed directly in its ticket's place", () => {
  const runs = [run("t-1", "gone", "w1"), run("t-2", null, "w2", null)];
  assert.deepEqual(shown([agent("w1"), agent("w2")], [studio({ runs })]).sections, [
    ["Importer", "run: Ticket t-1"],
    ["Inbox", "run: Ticket t-2"],
  ]);
});

test("workstreams are listed oldest first, a closed one as well, and one without agents is not", () => {
  const closed = { id: "w-old", title: "Old reports" };
  const workstreams = [closed, IMPORTER, BILLING];
  const agents = [agent("b", { workstream: BILLING.id }), agent("c", { workstream: closed.id })];
  assert.deepEqual(shown(agents, [studio({ workstreams })]).sections, [["Old reports", "Agent c"], ["Billing", "Agent b"], ["Inbox"]]);
  assert.deepEqual(shown([], [studio({ workstreams })]).sections, [["Inbox"]]);
});

test("a workstream that can't be read keeps the threads that hold its tickets or once had its title", () => {
  const damaged = (titles: Titles) => shown([agent("a")], [studio({ workstreams: [], leases: [lease("a", "w-x")] }, titles)]).sections[0];
  assert.deepEqual(damaged(NO_TITLES), ["w-x", "Agent a"]);
  assert.deepEqual(damaged({ workstreams: { "w-x": "Known" }, tickets: {} }), ["Known", "Agent a"]);
  const labelled = agent("a", { studio: WORK, workstream: "w-x" });
  const known = studio({ workstreams: [] }, { workstreams: { "w-x": "Known" }, tickets: {} });
  assert.deepEqual(shown([labelled], [known]).sections, [["Known", "Agent a"], ["Inbox"]]);
});

test("a worker that has no active run any more is another agent", () => {
  const replaced = agent("w1", workerOf("a", "t-1", IMPORTER.id));
  assert.deepEqual(shown([replaced], [studio({ runs: [run("t-1", null, "w2")] })]).others, ["w1"]);
});

test("a run says how its worker is, or that there is none to open", () => {
  const states = [run("t-1", null, "w1"), run("t-2", null, "w2"), run("t-3", null, "offline"), run("t-4", null, null)];
  const agents = [agent("w1", {}, { status: "running" }), agent("w2", {}, { status: "error" })];
  const { runs } = grouped(agents, [studio({ runs: states })]).studios[0]!.workstreams[0]!;
  assert.deepEqual(runs.map(({ state, worker }) => [state, worker?.ref.id]), [["running", "w1"], ["failed", "w2"], ["unreachable", undefined], ["starting", undefined]]);
  assert.equal(failedIn(runs), 1);
  assert.deepEqual([runs[2]!.ticket, runs[2]!.repository, runs[2]!.host], ["t-3", "site", "local"]);
});

test("while the CLI fails, labels alone group the agents, under the last known titles", () => {
  const titles = { workstreams: { [IMPORTER.id]: "Importer", [BILLING.id]: "Billing" }, tickets: { "t-1": "Parse epics" } };
  const agents = [
    agent("b", { studio: WORK, workstream: BILLING.id }),
    agent("a", { studio: WORK, workstream: IMPORTER.id }),
    agent("new", { studio: WORK, workstream: "w-new" }),
    agent("i", { studio: WORK }),
    agent("bare", { workstream: "w-new" }),
    agent("other"),
    agent("w1", workerOf("a", "t-1", IMPORTER.id)),
    agent("w2", workerOf("gone", "t-2", BILLING.id)),
    agent("w3", workerOf("gone", "t-3")),
  ];
  assert.deepEqual(shown(agents, [studio(null, titles)]), {
    sections: [
      ["Importer", { "Agent a": ["Parse epics"] }],
      ["Billing", "Agent b", "run: t-2"],
      ["w-new", "Agent new", "Agent bare"],
      ["Inbox", "Agent i", "run: t-3"],
    ],
    others: ["other"],
  });
});

test("of two studios, an agent is in the one that its label names or whose query mentions it", () => {
  const garden = { id: "w-garden", title: "Garden" };
  const work = studio({ leases: [lease("leased", IMPORTER.id)] });
  const home = studio({ workstreams: [garden], leases: [lease("both", null)] }, NO_TITLES, HOME);
  const agents = [agent("leased", { studio: HOME }), agent("both", { studio: WORK }), agent("labelled", { studio: HOME }), agent("bare", { workstream: garden.id })];
  assert.deepEqual(shown(agents, [work, home]).sections, [
    ["Importer", "Agent leased"],
    ["Inbox"],
    ["Garden", "Agent bare"],
    ["Inbox", "Agent both", "Agent labelled"],
  ]);
});

test("when one of two studios fails, the other keeps to its query", () => {
  const home = studio(null, NO_TITLES, HOME);
  const agents = [
    agent("a", { studio: WORK, workstream: "w-gone" }),
    agent("b", { studio: HOME, workstream: "w-garden" }),
    agent("c", { workstream: "w-gone" }),
    agent("replaced", workerOf("a", "t-1", IMPORTER.id)),
    agent("w1", { ...workerOf("b", "t-2", "w-garden"), studio: HOME }),
  ];
  assert.deepEqual(shown(agents, [studio({}), home]), {
    sections: [["Inbox", "Agent a"], ["w-garden", { "Agent b": ["t-2"] }], ["Inbox"]],
    others: ["c", "replaced"],
  });
});
