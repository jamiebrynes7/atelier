import type { Labels } from "../shared/labels.ts";
import { IDLE } from "../shared/testing.ts";
import { NO_NOTES } from "../shared/notes.ts";
import type { Overview } from "../shared/studios.ts";
import { NO_TITLES } from "../shared/titles.ts";
import type { ListedAgent } from "./agents.ts";
import type { KnownStudio } from "./grouping.ts";

export function agent(id: string, labels: Labels = {}, changes: Partial<ListedAgent> = {}): ListedAgent {
  const ref = { kind: "agent", key: `host/${id}`, hostId: "host", id } as const;
  return { ...IDLE, ref, title: `Agent ${id}`, provider: "claude", labels, ...changes };
}

export const IMPORTER = { id: "w-imp", title: "Importer" };

export const FINISHED = {
  notes: { ...NO_NOTES, turn: { phase: "ended", ended_at: "2026-12-30T10:00:00Z", has_running_subagent: false, status: { kind: "archivable" } } },
} as const;

export function run(id: string, thread: string | null, worker: string | null = null, changes: Partial<Overview["runs"][number]> = {}): Overview["runs"][number] {
  return { id, ticket: { id, title: `Ticket ${id}` }, workstream: IMPORTER.id, thread, worker, repository: "site", host: "local", stage: "working", ...changes };
}

export function studio(overview: Partial<Overview> | null, isPending = false): KnownStudio {
  return {
    studio: { directory: "/work", name: "work" },
    overview: overview && { workstreams: [IMPORTER], leases: [], runs: [], inbox_drafts: 0, ...overview },
    isPending,
    titles: NO_TITLES,
  };
}
