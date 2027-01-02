import type { BacklogTicket } from "./groups.ts";

export type Blocker = { kind: "open"; ticket: BacklogTicket } | { kind: "closed" | "unreadable" | "unknown" };

export function blockerOf(id: string, { openBlockers, tickets }: { openBlockers: readonly string[]; tickets: readonly BacklogTicket[] | null }): Blocker {
  const ticket = tickets?.find((other) => other.id === id);
  if (ticket) return { kind: "open", ticket };
  if (!openBlockers.includes(id)) return { kind: "closed" };
  return { kind: tickets === null ? "unknown" : "unreadable" };
}
