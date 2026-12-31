import type { Observed } from "../shared/standing.ts";

export type AgentState = "needs you" | "failed" | "running" | "finished" | "idle";

export function stateOf(agent: Observed): AgentState {
  if (agent.question !== null || agent.attentionReason === "permission") return "needs you";
  if (agent.requiresAttention && agent.attentionReason === "error") return "failed";
  if (agent.status === "running" || agent.backgroundWork.count > 0) return "running";
  return agent.requiresAttention ? "finished" : "idle";
}
