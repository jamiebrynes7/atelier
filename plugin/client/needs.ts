import type { Need, Standing } from "../shared/standing.ts";
import type { ListedAgent } from "./agents.ts";
import type { Groups, KnownStudio, Section } from "./grouping.ts";
import type { Threadless } from "./threadless.ts";

export interface NeedRow extends Need {
  key: string;
  agent: ListedAgent | null;
  state: Standing["state"];
  place: string;
  threadless: Threadless | null;
}

export const INBOX = "Inbox";

export function needsIn({ studios }: Groups<KnownStudio>, threadless: readonly Threadless[] = []): NeedRow[] {
  const answered = studios.filter(({ of }) => !of.isPending);
  const rows = answered.flatMap(({ of: { studio }, workstreams, inbox }) => {
    const placeOf = (id: string | null) => workstreams.find((workstream) => workstream.id === id)?.title ?? id ?? INBOX;
    return [
      ...workstreams.flatMap((workstream) => rowsOf(workstream, workstream.title)),
      ...rowsOf(inbox, INBOX),
      ...threadless.filter(({ directory }) => directory === studio.directory).map((run) => rowWithoutThread(run, placeOf(run.workstream))),
    ];
  });
  return rows.sort((a, b) => rank(a) - rank(b) || a.since.localeCompare(b.since) || a.key.localeCompare(b.key));
}

function rowsOf({ threads, runs }: Section, place: string): NeedRow[] {
  const all = [...threads, ...threads.flatMap((thread) => thread.runs), ...runs];
  return all.flatMap(({ agent, state, need }) => {
    if (!agent || !need) return [];
    return [{ text: need.text, since: need.since, key: agent.ref.key, agent, state, place, threadless: null }];
  });
}

function rowWithoutThread(threadless: Threadless, place: string): NeedRow {
  const { directory, ticket, title, worker, since } = threadless;
  return { key: JSON.stringify([directory, ticket]), agent: worker, state: "needs you", text: `${title} has no thread`, since, place, threadless };
}

function rank({ state }: NeedRow): number {
  return state === "failed" ? 0 : 1;
}
