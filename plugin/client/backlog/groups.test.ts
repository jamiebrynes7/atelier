import assert from "node:assert/strict";
import { test } from "node:test";
import type { Backlog } from "../../shared/backlog.ts";
import { type Group, groupsIn, type Narrowed, narrowed, repositoriesIn } from "./groups.ts";
import { backlogWith, ticket } from "./testing.ts";

const IMPORTER = { id: "w-imp", title: "Importer", created_at: "2026-12-02T10:00:00Z" };
const SPEED = { id: "w-spd", title: "Page speed", created_at: "2026-12-01T10:00:00.5Z" };
const ALL: Narrowed = { search: "", repository: null };

const shown = (groups: Group[]) => groups.map(({ title, tickets }) => [title, tickets.map(({ id }) => id)]);

const BACKLOG: Backlog = backlogWith({
  workstreams: [IMPORTER, SPEED],
  tickets: [
    ticket("t-1", { title: "Parse epics", workstream: "w-imp", repositories: ["shop", "site"] }),
    ticket("t-2", { title: "Load pictures late", workstream: "w-spd", repositories: ["site"] }),
    ticket("t-3", { title: "Try passkeys" }),
  ],
});

test("workstreams come oldest first, then the inbox, also when they are empty", () => {
  assert.deepEqual(shown(groupsIn(BACKLOG)), [
    ["Page speed", ["t-2"]],
    ["Importer", ["t-1"]],
    ["Inbox", ["t-3"]],
  ]);
  assert.deepEqual(shown(groupsIn(backlogWith({ workstreams: [IMPORTER] }))), [
    ["Importer", []],
    ["Inbox", []],
  ]);
});

test("a ticket whose workstream can't be read is listed all the same", () => {
  const tickets = [ticket("t-1", { workstream: "w-old" }), ticket("t-2", { workstream: "w-bad" })];
  const { overview } = backlogWith({});
  const groups = groupsIn(backlogWith({ tickets, overview: { ...overview, workstreams: [{ id: "w-old", title: "Old" }] } }));
  assert.deepEqual(shown(groups), [
    ["w-bad", ["t-2"]],
    ["Old", ["t-1"]],
    ["Inbox", []],
  ]);
  assert.deepEqual(groups.map(({ hasText }) => hasText), [false, false, false]);
});

test("a group is sorted by state, then by priority, then oldest first", () => {
  const draft = { status: "draft" } as const;
  const tickets = [
    ticket("draft", { ...draft, priority: "high" }),
    ticket("blocked", { open_blockers: ["draft"], priority: "high" }),
    ticket("ready-low", { priority: "low", created_at: "2026-01-01T10:00:00Z" }),
    ticket("ready-new", { created_at: "2026-12-03T10:00:00.25Z" }),
    ticket("ready-old", { created_at: "2026-12-03T10:00:00Z" }),
    ticket("ready-high", { priority: "high", created_at: "2026-12-09T10:00:00Z" }),
    ticket("held", { lease: { thread: "thread", state: "held" } }),
    ticket("running", { status: "accepted" }),
  ];
  const [inbox] = groupsIn(backlogWith({ tickets }));
  assert.deepEqual(inbox?.tickets.map(({ id }) => id), ["running", "held", "ready-high", "ready-old", "ready-new", "ready-low", "blocked", "draft"]);
});

test("a search finds titles and ids in any group, and leaves out the groups without a match", () => {
  const found = (search: string, repository: string | null = null) => shown(narrowed(groupsIn(BACKLOG), { search, repository }));
  assert.deepEqual(found(" EPICS "), [["Importer", ["t-1"]]]);
  assert.deepEqual(found("T-3"), [["Inbox", ["t-3"]]]);
  assert.deepEqual(found("nothing like it"), []);
  assert.deepEqual(found("p", "site"), [
    ["Page speed", ["t-2"]],
    ["Importer", ["t-1"]],
  ]);
});

test("the filter shows the tickets about a repository, and always the inbox", () => {
  const about = (repository: string | null) => shown(narrowed(groupsIn(BACKLOG), { ...ALL, repository }));
  assert.deepEqual(about("shop"), [
    ["Importer", ["t-1"]],
    ["Inbox", []],
  ]);
  assert.equal(about(null).length, 3);
});

test("the filter offers each repository that a ticket is about once", () => {
  const other = backlogWith({ tickets: [ticket("t-9", { repositories: ["app", "site"] })] });
  assert.deepEqual(repositoriesIn([BACKLOG, null, other]), ["app", "shop", "site"]);
});
