import type { PluginAgentSnapshot } from "@getpaseo/plugin";

export type AgentState = "needs you" | "failed" | "running" | "finished" | "idle";

type Observed = Pick<PluginAgentSnapshot, "status" | "attentionReason" | "requiresAttention" | "backgroundWork">;

export function stateOf({ status, attentionReason, requiresAttention, backgroundWork }: Observed): AgentState {
  if (attentionReason === "permission") return "needs you";
  if (requiresAttention && attentionReason === "error") return "failed";
  if (status === "running" || backgroundWork.count > 0) return "running";
  return requiresAttention ? "finished" : "idle";
}
