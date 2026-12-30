import type { ListedAgent } from "./agents.ts";
import type { Groups, KnownStudio, Section } from "./grouping.ts";
import type { Standing } from "./standing.ts";
import type { Need } from "./state.ts";

export interface NeedRow extends Need {
  agent: ListedAgent;
  state: Standing["state"];
  place: string;
}

export const INBOX = "Inbox";

export function needsIn({ studios }: Groups<KnownStudio>): NeedRow[] {
  const answered = studios.filter(({ of }) => !of.isPending);
  const rows = answered.flatMap(({ workstreams, inbox }) => [
    ...workstreams.flatMap((workstream) => rowsOf(workstream, workstream.title)),
    ...rowsOf(inbox, INBOX),
  ]);
  return rows.sort((a, b) => rank(a) - rank(b) || a.since.localeCompare(b.since) || a.agent.ref.key.localeCompare(b.agent.ref.key));
}

function rowsOf({ threads, runs }: Section, place: string): NeedRow[] {
  const all = [...threads, ...threads.flatMap((thread) => thread.runs), ...runs];
  return all.flatMap(({ agent, state, need }) => (agent && need ? [{ ...need, agent, state, place }] : []));
}

function rank({ state }: NeedRow): number {
  return state === "failed" ? 0 : 1;
}
