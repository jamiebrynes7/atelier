import { NO_NOTES } from "./notes.ts";
import type { Judged } from "./standing.ts";

export const NOW = Date.parse("2026-12-30T12:00:00.000Z");

export function ago(ms: number): string {
  return new Date(NOW - ms).toISOString();
}

export const IDLE: Judged = {
  status: "idle",
  attentionReason: null,
  requiresAttention: false,
  backgroundWork: { count: 0 },
  question: null,
  createdAt: "2026-12-30",
  notes: NO_NOTES,
};
