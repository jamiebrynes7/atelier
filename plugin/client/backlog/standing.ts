import type { Backlog, ListedTicket } from "../../shared/backlog.ts";

export const STATES = ["running", "held", "ready", "blocked", "draft"] as const;

export type TicketState = (typeof STATES)[number];

export function holderOf({ lease }: Pick<ListedTicket, "lease">): string | null {
  return lease && lease.state !== "dropped" ? lease.thread : null;
}

export function stateOf(ticket: ListedTicket, { runs }: Backlog["overview"]): TicketState {
  if (ticket.status === "accepted" || runs.some((run) => run.ticket.id === ticket.id)) return "running";
  if (holderOf(ticket) !== null) return "held";
  if (ticket.open_blockers.length > 0) return "blocked";
  return ticket.status === "draft" ? "draft" : "ready";
}
