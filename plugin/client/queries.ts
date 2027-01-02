import { queryOptions } from "@tanstack/react-query";
import type { Answer } from "../shared/answers.ts";
import { type Backlog, readBacklog, readTicket, readWorkstream, type TicketText, type WorkstreamText } from "../shared/backlog.ts";
import { type Finished, readFinished } from "../shared/finished.ts";
import { type History, readHistory, readRun, type ShownRun } from "../shared/history.ts";
import type { Need } from "../shared/standing.ts";
import { listStudios, type Overview, readOverview, type Studio } from "../shared/studios.ts";
import type { ListedAgent } from "./agents.ts";
import { keepingLast, type Latest } from "./latest.ts";

const ASKING = { networkMode: "always", retry: false } as const;
const POLL_EVERY_MS = 3_000;
const POLLING = { refetchInterval: POLL_EVERY_MS, ...ASKING } as const;

export const BACKLOG_EVERY_MS = 10_000;
const HISTORY_EVERY_MS = 30_000;
export const RETRY_EVERY_MS = 30_000;

type Ask<Input, Value> = (input: Input) => Promise<Answer<Value>>;

export function studiosQuery(list: () => Promise<Studio[]>) {
  return queryOptions({ queryKey: [listStudios.name], queryFn: list, initialData: [] as Studio[], ...POLLING });
}

export function overviewQuery({ directory }: Studio, ask: Ask<{ directory: string }, Overview>) {
  return queryOptions({ queryKey: [readOverview.name, directory], queryFn: keepingLast(() => ask({ directory })), ...POLLING });
}

export function backlogQuery(of: { directory: string }, ask: Ask<typeof of, Backlog>) {
  return whileViewed([readBacklog.name, of.directory], () => ask(of));
}

export function ticketQuery(of: { directory: string; ticket: string }, ask: Ask<typeof of, TicketText>) {
  return whileViewed([readTicket.name, of.directory, of.ticket], () => ask(of));
}

export function workstreamQuery(of: { directory: string; workstream: string }, ask: Ask<typeof of, WorkstreamText>) {
  return whileViewed([readWorkstream.name, of.directory, of.workstream], () => ask(of));
}

function whileViewed<Value>(queryKey: string[], read: () => Promise<Answer<Value>>) {
  return queryOptions<Latest<Value>>({ queryKey, queryFn: keepingLast(read), staleTime: 0, refetchInterval: BACKLOG_EVERY_MS, ...ASKING });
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

function historyKey({ directory, ticket }: { directory: string; ticket: string }): string[] {
  return [readHistory.name, directory, ticket];
}

export function historyQuery(of: { directory: string; ticket: string }, ask: Ask<typeof of, History>) {
  return queryOptions({
    queryKey: historyKey(of),
    queryFn: keepingLast(() => ask(of)),
    staleTime: 0,
    refetchInterval: HISTORY_EVERY_MS,
    ...ASKING,
  });
}

function whenShown<Value>(queryKey: string[], read: () => Promise<Answer<Value>>) {
  return queryOptions<Latest<Value>>({
    queryKey,
    queryFn: keepingLast(read),
    staleTime: 0,
    refetchOnWindowFocus: false,
    refetchInterval: ({ state: { data } }) => (data && data.error !== null ? RETRY_EVERY_MS : false),
    ...ASKING,
  });
}

export function finishedHistoryQuery(of: { directory: string; ticket: string }, ask: Ask<typeof of, History>) {
  return whenShown(historyKey(of), () => ask(of));
}

export function finishedQuery(of: { directory: string; thread: string }, ask: Ask<typeof of, Finished>) {
  return whenShown([readFinished.name, of.directory, of.thread], () => ask(of));
}

export function criteriaQuery(of: { directory: string; run: string }, ask: Ask<typeof of, ShownRun>) {
  return queryOptions({
    queryKey: [readRun.name, "criteria", of.directory, of.run],
    queryFn: async () => (await valueFrom(ask(of))).criteria,
    staleTime: Number.POSITIVE_INFINITY,
    refetchInterval: ({ state }) => (state.data === undefined ? RETRY_EVERY_MS : false),
    ...ASKING,
  });
}

export function runQuery(of: { directory: string; run: string }, reportedAt: string, ask: Ask<typeof of, ShownRun>) {
  return queryOptions({
    queryKey: [readRun.name, of.directory, of.run, reportedAt],
    queryFn: () => valueFrom(ask(of)),
    staleTime: Number.POSITIVE_INFINITY,
    ...ASKING,
  });
}

async function valueFrom<Value>(asked: Promise<Answer<Value>>): Promise<Value> {
  const answer = await asked;
  if (answer.status === "failed") throw new Error(answer.error);
  return answer.value;
}
