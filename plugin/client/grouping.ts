import { isFinished, runStanding, type Standing, threadStanding } from "../shared/standing.ts";
import { isUnfinished, type Overview, type Studio } from "../shared/studios.ts";
import type { Titles } from "../shared/titles.ts";
import type { ListedAgent } from "./agents.ts";

export interface KnownStudio {
  studio: Studio;
  overview: Overview | null;
  isPending: boolean;
  titles: Titles;
}

type Worked = (Standing & { agent: ListedAgent }) | { agent: null; state: "starting" | "unreachable"; need: null };

export type Run = Worked & {
  id: string;
  ticket: string;
  title: string;
  repository: string | null;
  host: string | null;
  isUnfinished: boolean;
  directory: string;
};

export type Thread = Standing & {
  agent: ListedAgent;
  title: string;
  runs: Run[];
  isFinished: boolean;
};

export interface Section {
  threads: Thread[];
  runs: Run[];
}

export interface WorkstreamSection extends Section {
  id: string;
  title: string;
}

export interface StudioGroups<Known extends KnownStudio> {
  of: Known;
  workstreams: WorkstreamSection[];
  inbox: Section;
}

export interface Groups<Known extends KnownStudio> {
  studios: StudioGroups<Known>[];
  others: ListedAgent[];
}

interface Place {
  studio: KnownStudio;
  workstream: string | null;
}

interface PlacedRun extends Place {
  run: Run;
  thread: string | null;
}

interface PlacedThread extends Place {
  thread: Thread;
}

interface Holder extends Place {
  agent: ListedAgent;
  title: string;
  holdsLease: boolean;
  runs: Run[];
}

export function grouped<Known extends KnownStudio>(agents: readonly ListedAgent[], studios: readonly Known[], now: number): Groups<Known> {
  const runs = studios.flatMap((studio) => (studio.overview ? recordedRuns(studio, studio.overview, agents, now) : labelledRuns(studio, agents, now)));
  const workers = new Set(runs.map(({ run }) => run.agent?.ref.id));
  const holders = new Map<string, Holder>();
  const others: ListedAgent[] = [];
  for (const agent of agents) {
    if (workers.has(agent.ref.id)) continue;
    const holder = holderOf(agent, studios);
    if (holder) holders.set(agent.ref.id, holder);
    else others.push(agent);
  }
  const loose: PlacedRun[] = [];
  for (const placed of runs) {
    const holder = placed.thread === null ? undefined : holders.get(placed.thread);
    if (holder) holder.runs.push(placed.run);
    else loose.push(placed);
  }
  const threads = [...holders.values()].map((holder) => threadOf(holder, now));
  return { studios: studios.map((studio) => ({ of: studio, ...groupsOf(studio, threads, loose) })), others };
}

const URGENCY = ["failed", "needs you", "running", "accepted", "waiting", "idle"] as const satisfies readonly Standing["state"][];

export type Dotted = (typeof URGENCY)[number];

export function spoken(state: Run["state"]): string {
  return state === "accepted" ? "ready to merge" : state;
}

export function dotOf({ agent, state }: Run): Dotted {
  return agent ? state : "idle";
}

export function mostUrgent(runs: readonly Run[]): Dotted {
  const dots = runs.map(dotOf);
  return URGENCY.find((dot) => dots.includes(dot)) ?? "idle";
}

export function runsThat(is: Standing["state"], runs: readonly Run[]): number {
  return runs.filter(({ state }) => state === is).length;
}

function recordedRuns(studio: KnownStudio, { runs }: Overview, agents: readonly ListedAgent[], now: number): PlacedRun[] {
  return runs.map(({ id, ticket, workstream, thread, worker, repository, host, stage }) => {
    const agent = agents.find(({ ref }) => ref.id === worker);
    const worked: Worked = agent
      ? { agent, ...runStanding(agent, { title: ticket.title, stage }, now) }
      : { agent: null, state: worker === null ? "starting" : "unreachable", need: null };
    return { studio, workstream, thread, run: { id, ticket: ticket.id, title: ticket.title, repository, host, directory: studio.studio.directory, isUnfinished: isUnfinished({ stage }), ...worked } };
  });
}

function labelledRuns(studio: KnownStudio, agents: readonly ListedAgent[], now: number): PlacedRun[] {
  return agents.flatMap((agent) => {
    const { run: id, ticket = id, workstream = null, thread = null, repository = null, studio: directory } = agent.labels;
    if (id === undefined || ticket === undefined || directory !== studio.studio.directory) return [];
    const title = studio.titles.tickets[ticket] ?? ticket;
    const standing = runStanding(agent, { title, stage: null }, now);
    return [{ studio, workstream, thread, run: { id, ticket, title, repository, host: null, directory: studio.studio.directory, isUnfinished: true, agent, ...standing } }];
  });
}

function threadOf({ studio, workstream, agent, title, holdsLease, runs }: Holder, now: number): PlacedThread {
  const standing = threadStanding(agent, { title, holdsLease, hasRuns: runs.length > 0 }, now);
  return { studio, workstream, thread: { agent, title, runs, isFinished: isFinished(agent, holdsLease), ...standing } };
}

function holderOf(agent: ListedAgent, studios: readonly KnownStudio[]): Holder | null {
  const { labels } = agent;
  const own = studios.find(({ studio }) => studio.directory === labels.studio);
  const ownFirst = own ? [own, ...studios.filter((studio) => studio !== own)] : studios;
  const held = ownFirst.flatMap((studio) => {
    const leases = studio.overview?.leases ?? [];
    return leases.filter(({ thread }) => thread === agent.ref.id).map(({ ticket, workstream }) => ({ studio, ticket, workstream }));
  });
  const leased = held.find(({ workstream }) => workstream !== null);
  const isWorker = labels.run !== undefined;
  const labelled = isWorker ? null : labelledPlace(agent, own, studios);
  const inInbox = held[0] ?? (own && !isWorker ? { studio: own, workstream: null } : null);
  const place = leased ?? labelled ?? inInbox;
  if (!place) return null;
  const title = agent.title || (leased ?? held[0])?.ticket.title || agent.provider;
  return { ...place, agent, title, holdsLease: held.length > 0, runs: [] };
}

export function threadTitleOf(agent: ListedAgent, studios: readonly KnownStudio[]): string | null {
  return holderOf(agent, studios)?.title ?? null;
}

function labelledPlace({ labels }: ListedAgent, own: KnownStudio | undefined, studios: readonly KnownStudio[]): Place | null {
  const { workstream } = labels;
  if (workstream === undefined) return null;
  const candidates = labels.studio === undefined ? studios : own ? [own] : [];
  const studio =
    candidates.find(({ overview, titles }) => overview?.workstreams.some(({ id }) => id === workstream) || workstream in titles.workstreams) ??
    (candidates.length === 1 && candidates[0]!.overview === null ? candidates[0] : undefined);
  return studio ? { studio, workstream } : null;
}

function groupsOf(studio: KnownStudio, threads: readonly PlacedThread[], runs: readonly PlacedRun[]): Omit<StudioGroups<KnownStudio>, "of"> {
  const sectionOf = (id: string | null): Section => {
    const isHere = (place: Place) => place.studio === studio && place.workstream === id;
    return { threads: threads.filter(isHere).map(({ thread }) => thread), runs: runs.filter(isHere).map(({ run }) => run) };
  };
  const here = [...threads, ...runs].filter((place) => place.studio === studio);
  const used = new Set(here.flatMap(({ workstream }) => workstream ?? []));
  const { titles, overview } = studio;
  const current = Object.fromEntries((overview?.workstreams ?? []).map(({ id, title }) => [id, title]));
  const oldestFirst = overview ? { ...current, ...titles.workstreams, ...current } : titles.workstreams;
  const known = Object.keys(oldestFirst).filter((id) => used.has(id));
  const unknown = [...used].filter((id) => !(id in oldestFirst)).sort();
  return {
    workstreams: [...known, ...unknown].map((id) => ({ id, title: oldestFirst[id] ?? id, ...sectionOf(id) })),
    inbox: sectionOf(null),
  };
}
