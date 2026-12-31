import { queryOptions } from "@tanstack/react-query";
import type { Answer } from "../shared/answers.ts";
import { type History, readHistory, readRun, type ShownRun } from "../shared/history.ts";
import type { Need } from "../shared/standing.ts";
import { listStudios, type Overview, readOverview, type Studio } from "../shared/studios.ts";
import type { ListedAgent } from "./agents.ts";
import { keepingLast } from "./latest.ts";

const ASKING = { networkMode: "always", retry: false } as const;
const POLL_EVERY_MS = 3_000;
const POLLING = { refetchInterval: POLL_EVERY_MS, ...ASKING } as const;

export const HISTORY_EVERY_MS = 30_000;

type Ask<Input, Value> = (input: Input) => Promise<Answer<Value>>;

export function studiosQuery(list: () => Promise<Studio[]>) {
  return queryOptions({ queryKey: [listStudios.name], queryFn: list, initialData: [] as Studio[], ...POLLING });
}

export function overviewQuery({ directory }: Studio, ask: Ask<{ directory: string }, Overview>) {
  return queryOptions({ queryKey: [readOverview.name, directory], queryFn: keepingLast(() => ask({ directory })), ...POLLING });
}

export function questionQuery({ ref }: Pick<ListedAgent, "ref">, read: () => Promise<Need | null>) {
  return queryOptions({
    queryKey: ["open question", ref.key],
    queryFn: read,
    staleTime: Number.POSITIVE_INFINITY,
    refetchInterval: ({ state }) => (state.data === undefined ? POLL_EVERY_MS : false),
    ...ASKING,
  });
}

export function historyQuery(of: { directory: string; ticket: string }, ask: Ask<typeof of, History>) {
  return queryOptions({
    queryKey: [readHistory.name, of.directory, of.ticket],
    queryFn: keepingLast(() => ask(of)),
    staleTime: 0,
    refetchInterval: HISTORY_EVERY_MS,
    ...ASKING,
  });
}

export function runQuery(of: { directory: string; run: string }, reportedAt: string, ask: Ask<typeof of, ShownRun>) {
  return queryOptions({
    queryKey: [readRun.name, of.directory, of.run, reportedAt],
    queryFn: async () => {
      const answer = await ask(of);
      if (answer.status === "failed") throw new Error(answer.error);
      return answer.value;
    },
    staleTime: Number.POSITIVE_INFINITY,
    ...ASKING,
  });
}
