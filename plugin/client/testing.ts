import { NO_NOTES } from "../shared/notes.ts";
import type { Labels, ListedAgent } from "./agents.ts";

export const NOW = Date.parse("2026-12-30T12:00:00.000Z");

export function ago(ms: number): string {
  return new Date(NOW - ms).toISOString();
}

export function agent(id: string, labels: Labels = {}, changes: Partial<ListedAgent> = {}): ListedAgent {
  const ref = { kind: "agent", key: `host/${id}`, hostId: "host", id } as const;
  const state = { status: "idle", attentionReason: null, requiresAttention: false, backgroundWork: { count: 0 } } as const;
  const asks = { question: null, notes: NO_NOTES };
  return { ref, title: `Agent ${id}`, provider: "claude", createdAt: "2026-12-30", labels, ...state, ...asks, ...changes };
}
