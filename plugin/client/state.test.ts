import assert from "node:assert/strict";
import { test } from "node:test";
import { type AgentState, stateOf, workStateOf } from "./state.ts";

const IDLE = { status: "idle", attentionReason: null, requiresAttention: false, backgroundWork: { count: 0 } } as const;

test("an agent has the state of Paseo's own sidebar, except that one waiting for background work is running", () => {
  const cases: [Partial<Parameters<typeof stateOf>[0]>, AgentState][] = [
    [{}, "idle"],
    [{ status: "running" }, "running"],
    [{ backgroundWork: { count: 1 } }, "running"],
    [{ requiresAttention: true, attentionReason: "finished" }, "finished"],
    [{ status: "running", requiresAttention: true, attentionReason: "permission" }, "needs you"],
    [{ status: "error", requiresAttention: true, attentionReason: "error" }, "failed"],
    [{ status: "error", attentionReason: "error" }, "idle"],
  ];
  for (const [agent, state] of cases) assert.equal(stateOf({ ...IDLE, ...agent }), state);
});

test("a thread or run is failed until it runs again, and has no state for finished", () => {
  const cases: [Partial<Parameters<typeof workStateOf>[0]>, AgentState][] = [
    [{}, "idle"],
    [{ status: "running" }, "running"],
    [{ backgroundWork: { count: 1 } }, "running"],
    [{ requiresAttention: true, attentionReason: "finished" }, "idle"],
    [{ status: "running", requiresAttention: true, attentionReason: "permission" }, "needs you"],
    [{ status: "error", requiresAttention: true, attentionReason: "error" }, "failed"],
    [{ status: "error" }, "failed"],
    [{ status: "closed", requiresAttention: true, attentionReason: "error" }, "failed"],
    [{ status: "running", requiresAttention: true, attentionReason: "error" }, "running"],
  ];
  for (const [agent, state] of cases) assert.equal(workStateOf({ ...IDLE, ...agent }), state);
});
