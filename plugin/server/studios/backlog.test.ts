import assert from "node:assert/strict";
import { test, type TestContext } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { ticketText, workstreamText } from "../../shared/backlog.ts";
import { backlogOf, ticketOf, workstreamOf } from "./backlog.ts";
import { type Failure, FakeStudio } from "./testing.ts";

const { files, tickets, workstreams, ticket, workstream } = contract.backlog;
const { kinds } = contract.capture;
const ANSWERS = { "ticket list": tickets, "workstream list": workstreams, "kind list": { ...kinds, unreadable: [] }, "overview --json": contract.overview, "ticket show": ticket, "workstream show": workstream };

async function studioWith(t: TestContext, changes: Record<string, object | Failure> = {}): Promise<FakeStudio> {
  const studio = await FakeStudio.create(t);
  await studio.answer({ ...ANSWERS, ...changes });
  return studio;
}

test("the backlog is every open ticket and workstream that the CLI prints, without their texts", async (t) => {
  const studio = await studioWith(t);
  const answer = await backlogOf(studio.root);
  assert.ok(answer.status === "read");
  const { value } = answer;
  assert.deepEqual(value.tickets.map(({ id }) => id), tickets.tickets.map(({ id }) => id));
  assert.deepEqual(value.workstreams, workstreams.workstreams.map(({ id, title, created_at }) => ({ id, title, created_at })));
  assert.deepEqual(value.kinds, kinds.kinds.map(({ name, icon, color }) => ({ name, icon, color })));
  assert.deepEqual(value.overview.runs.map(({ id }) => id), contract.overview.runs.map(({ id }) => id));
  assert.deepEqual(value.tickets[1], {
    id: "t-2m8x",
    title: "Keep blockers",
    kind: "bug",
    status: "ready",
    priority: "normal",
    created_at: "2026-12-29T12:00:00Z",
    repositories: ["site"],
    workstream: "w-3hq8",
    lease: null,
    open_blockers: ["t-7k2m"],
  });
  const calls = ["ticket list", "workstream list", "kind list", "overview"].map((asked) => `${asked} --json --studio ${studio.root}`);
  assert.deepEqual((await studio.calls()).sort(), calls.sort());
});

test("a file that can't be read is named once, and doesn't hide the others", async (t) => {
  const [damaged] = tickets.unreadable;
  assert.ok(damaged && damaged.path in files);
  const studio = await studioWith(t, { "workstream list": { ...workstreams, unreadable: [damaged] }, "kind list": kinds });
  const answer = await backlogOf(studio.root);
  assert.ok(answer.status === "read");
  assert.deepEqual(answer.value.unreadable, [damaged, ...kinds.unreadable]);
  assert.equal(answer.value.tickets.length, 3);
});

test("devices that ask at the same time share a call", async (t) => {
  const studio = await studioWith(t);
  await Promise.all([1, 2, 3, 4].map(() => backlogOf(studio.root)));
  assert.equal((await studio.calls()).filter((call) => call.startsWith("ticket list")).length, 2);
});

test("an opened ticket and a workstream are read with their text", async (t) => {
  const studio = await studioWith(t);
  assert.deepEqual(await ticketOf(studio.root, ticket.id), { status: "read", value: ticketText.parse(ticket) });
  assert.deepEqual(await workstreamOf(studio.root, workstream.id), { status: "read", value: workstreamText.parse(workstream) });
  assert.deepEqual(await studio.calls(), [`ticket show ${ticket.id} --json --studio ${studio.root}`, `workstream show ${workstream.id} --json --studio ${studio.root}`]);
});

test("whichever command fails, its error is the answer", async (t) => {
  for (const command of ["ticket list", "workstream list", "kind list", "overview --json"]) {
    const studio = await studioWith(t, { [command]: { fails: `atelier: ${command} is broken` } });
    assert.deepEqual(await backlogOf(studio.root), { status: "failed", error: `atelier: ${command} is broken` });
  }
  const studio = await studioWith(t, { "ticket show": [], "workstream show": [] });
  assert.deepEqual(await ticketOf(studio.root, "t-1"), { status: "failed", error: "atelier printed a ticket that can't be read" });
  assert.deepEqual(await workstreamOf(studio.root, "w-1"), { status: "failed", error: "atelier printed a workstream that can't be read" });
});
