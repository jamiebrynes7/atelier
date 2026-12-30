import type { PluginAgentSnapshot } from "@getpaseo/plugin";

export type AgentState = "needs you" | "failed" | "running" | "finished" | "idle";
export type WorkState = Exclude<AgentState, "finished">;

export type Observed = Pick<PluginAgentSnapshot, "status" | "attentionReason" | "requiresAttention" | "backgroundWork">;

export function stateOf(agent: Observed): AgentState {
  if (agent.attentionReason === "permission") return "needs you";
  if (agent.requiresAttention && agent.attentionReason === "error") return "failed";
  if (isRunning(agent)) return "running";
  return agent.requiresAttention ? "finished" : "idle";
}

export function workStateOf(agent: Observed): WorkState {
  if (agent.attentionReason === "permission") return "needs you";
  if (agent.status === "error") return "failed";
  if (isRunning(agent)) return "running";
  return agent.requiresAttention && agent.attentionReason === "error" ? "failed" : "idle";
}

function isRunning({ status, backgroundWork }: Observed): boolean {
  return status === "running" || backgroundWork.count > 0;
}
