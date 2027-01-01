import type { ListedAgent } from "./agents.ts";
import { isUnfinished } from "../shared/studios.ts";
import type { KnownStudio } from "./grouping.ts";

export const MISSING_FOR_MS = 60_000;

export interface Host {
  serverId: string;
  status: string;
}

export interface Threadless {
  directory: string;
  ticket: string;
  title: string;
  workstream: string | null;
  worker: ListedAgent | null;
  since: string;
}

export interface Seen {
  listed: readonly ListedAgent[];
  refs: readonly { id: string; hostId: string }[];
  hosts: readonly Host[];
}

export function threadlessRuns() {
  const lastHosts = new Map<string, string>();
  let missingSince = new Map<string, number>();

  function mayBeElsewhere(thread: string, worker: ListedAgent | null, hosts: readonly Host[]): boolean {
    const isOffline = ({ status }: Host) => status !== "online";
    const host = lastHosts.get(thread) ?? worker?.ref.hostId;
    if (host === undefined) return hosts.some(isOffline);
    const known = hosts.find(({ serverId }) => serverId === host);
    return known === undefined || isOffline(known);
  }

  return (studios: readonly KnownStudio[], { listed, refs, hosts }: Seen, now: number): Threadless[] => {
    for (const { id, hostId } of refs) lastHosts.set(id, hostId);
    const present = new Set(refs.map(({ id }) => id));
    const stillMissing = new Map<string, number>();
    const found = new Map<string, Threadless>();
    for (const { studio, overview } of studios) {
      if (overview === null) {
        for (const [key, since] of missingSince) if (directoryIn(key) === studio.directory) stillMissing.set(key, since);
        continue;
      }
      for (const { ticket, workstream, thread, worker: id } of overview.runs.filter(isUnfinished)) {
        const worker = listed.find(({ ref }) => ref.id === id) ?? null;
        if (thread !== null && (present.has(thread) || mayBeElsewhere(thread, worker, hosts))) continue;
        const key = JSON.stringify([studio.directory, ticket.id]);
        const since = missingSince.get(key) ?? now;
        stillMissing.set(key, since);
        const before = found.get(key);
        if (now - since < MISSING_FOR_MS || before?.worker) continue;
        found.set(key, { directory: studio.directory, ticket: ticket.id, title: ticket.title, workstream, worker, since: new Date(since).toISOString() });
      }
    }
    missingSince = stillMissing;
    return [...found.values()];
  };
}

function directoryIn(key: string): string {
  return (JSON.parse(key) as [string])[0];
}
