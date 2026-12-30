import type { PluginAgentSnapshot } from "@getpaseo/plugin";

export type AgentState = "needs you" | "failed" | "running" | "finished" | "idle";

export interface Need {
  text: string;
  since: string;
}

export type Observed = Pick<PluginAgentSnapshot, "status" | "attentionReason" | "requiresAttention" | "backgroundWork"> & {
  question: Need | null;
};

export function stateOf(agent: Observed): AgentState {
  if (agent.question !== null || agent.attentionReason === "permission") return "needs you";
  if (agent.requiresAttention && agent.attentionReason === "error") return "failed";
  if (agent.status === "running" || agent.backgroundWork.count > 0) return "running";
  return agent.requiresAttention ? "finished" : "idle";
}
