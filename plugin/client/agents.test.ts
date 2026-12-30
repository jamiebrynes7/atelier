import assert from "node:assert/strict";
import { test } from "node:test";
import type { PluginAgentSnapshot } from "@getpaseo/plugin";
import contract from "../contract.json" with { type: "json" };
import { metadataOf } from "../shared/notes.ts";
import { agentKeys, agentsIn, labelsIn } from "./agents.ts";

const groupKeyOf = agentKeys();

function snapshot(id: string, createdAt: string, changes: Partial<PluginAgentSnapshot> = {}): PluginAgentSnapshot {
  const ref = { kind: "agent", key: `host/${id}`, hostId: "host", id };
  const state = { status: "idle", attentionReason: null, requiresAttention: false, backgroundWork: { count: 0 }, pendingPermissions: [] };
  return { ref, title: id, provider: "claude", createdAt, lastActivityAt: createdAt, labels: {}, metadata: {}, ...state, ...changes } as PluginAgentSnapshot;
}

const ask = (id: string, title: string) => ({ id, provider: "claude", name: "AskUserQuestion", kind: "question" as const, title });

test("the labels of the CLI are known by its names", () => {
  assert.deepEqual(labelsIn({ ...contract.labels, other: "x" }), {
    studio: "/work/studio",
    workstream: "w-3hq8",
    thread: "9a41f4ab-21ec-4eee-b0b1-63dd7261e336",
    ticket: "t-7k2m",
    run: "t-7k2m-01",
    repository: "site",
  });
});

test("agents are listed oldest first, also when Paseo groups equal ones", () => {
  const [late, early, twin] = [snapshot("late", "2026-12-30"), snapshot("early", "2026-12-28", { title: null }), snapshot("twin", "2026-12-28", { title: null })];
  assert.equal(groupKeyOf(early), groupKeyOf(twin));
  const groups = [{ key: groupKeyOf(late), items: [late.ref] }, { key: groupKeyOf(early), items: [twin.ref, early.ref] }];
  assert.deepEqual(agentsIn(groups).map(({ ref, title }) => [ref.id, title]), [["early", null], ["twin", null], ["late", "late"]]);
});

test("only a change that the sidebar shows makes it draw again", () => {
  const agent = snapshot("a", "2026-12-28");
  assert.equal(groupKeyOf({ ...agent, updatedAt: "2026-12-31", lastActivityAt: "2026-12-31", labels: { other: "x" }, metadata: { other: 1 } }), groupKeyOf(agent));
  const pendingPermissions = [ask("p", "Which one?")];
  const metadata = metadataOf({ report: { reported_at: "2026-12-30T10:00:00Z" } });
  for (const change of [{ title: "b" }, { status: "running" as const }, { labels: contract.labels }, { pendingPermissions }, { metadata }]) {
    assert.notEqual(groupKeyOf({ ...agent, ...change }), groupKeyOf(agent));
  }
});

test("the first open question is shown, and waits since it was first seen, whatever its agent does", () => {
  const keyOf = agentKeys();
  const question = (lastActivityAt: string, pendingPermissions: ReturnType<typeof ask>[]) => {
    const agent = snapshot("a", "2026-12-28", { lastActivityAt, pendingPermissions });
    return agentsIn([{ key: keyOf(agent), items: [agent.ref] }])[0]!.question;
  };
  assert.deepEqual(question("10:00", [ask("p", "First?"), ask("q", "Second?")]), { text: "First?", since: "10:00" });
  assert.deepEqual(question("10:05", [ask("p", "First?"), ask("q", "Second?")]), { text: "First?", since: "10:00" });
  assert.deepEqual(question("10:08", [ask("q", "Second?")]), { text: "Second?", since: "10:00" });
  assert.deepEqual(question("10:10", [ask("r", "Third?")]), { text: "Third?", since: "10:10" });
  assert.equal(question("10:15", []), null);
});
