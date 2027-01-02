import type { Backlog, ListedTicket } from "../../shared/backlog.ts";

export function ticket(id: string, changes: Partial<ListedTicket> = {}): ListedTicket {
  return {
    id,
    title: `Ticket ${id}`,
    kind: "feature",
    status: "ready",
    priority: "normal",
    created_at: "2026-12-01T10:00:00Z",
    repositories: [],
    workstream: null,
    lease: null,
    open_blockers: [],
    ...changes,
  };
}

export function backlogWith(changes: Partial<Backlog>): Backlog {
  return { tickets: [], workstreams: [], kinds: [], overview: { workstreams: [], leases: [], runs: [], inbox_drafts: 0 }, unreadable: [], ...changes };
}
