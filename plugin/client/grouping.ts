import type { Overview, Studio } from "../shared/studios.ts";
import type { Titles } from "../shared/titles.ts";
import type { ListedAgent } from "./agents.ts";
import { type WorkState, workStateOf } from "./state.ts";

export interface KnownStudio {
  studio: Studio;
  overview: Overview | null;
  titles: Titles;
}

type Worked = { worker: ListedAgent; state: WorkState } | { worker: null; state: "starting" | "unreachable" };

export type Run = Worked & {
  id: string;
  ticket: string;
  title: string;
  repository: string | null;
  host: string | null;
};

export interface Thread {
  agent: ListedAgent;
  title: string;
  state: WorkState;
  runs: Run[];
}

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

export function grouped<Known extends KnownStudio>(agents: readonly ListedAgent[], studios: readonly Known[]): Groups<Known> {
  const runs = studios.flatMap((studio) => (studio.overview ? recordedRuns(studio, studio.overview, agents) : labelledRuns(studio, agents)));
  const workers = new Set(runs.map(({ run }) => run.worker?.ref.id));
  const threads = new Map<string, PlacedThread>();
  const others: ListedAgent[] = [];
  for (const agent of agents) {
    if (workers.has(agent.ref.id)) continue;
    const thread = threadOf(agent, studios);
    if (thread) threads.set(agent.ref.id, thread);
    else others.push(agent);
  }
  const loose: PlacedRun[] = [];
  for (const placed of runs) {
    const holder = placed.thread === null ? undefined : threads.get(placed.thread);
    if (holder) holder.thread.runs.push(placed.run);
    else loose.push(placed);
  }
  return { studios: studios.map((studio) => ({ of: studio, ...groupsOf(studio, [...threads.values()], loose) })), others };
}

export function failedIn(runs: readonly Run[]): number {
  return runs.filter(({ state }) => state === "failed").length;
}

function recordedRuns(studio: KnownStudio, { runs }: Overview, agents: readonly ListedAgent[]): PlacedRun[] {
  return runs.map(({ id, ticket, workstream, thread, worker: workerId, repository, host }) => {
    const worker = agents.find(({ ref }) => ref.id === workerId);
    const worked: Worked = worker ? { worker, state: workStateOf(worker) } : { worker: null, state: workerId === null ? "starting" : "unreachable" };
    return { studio, workstream, thread, run: { id, ticket: ticket.id, title: ticket.title, repository, host, ...worked } };
  });
}

function labelledRuns(studio: KnownStudio, agents: readonly ListedAgent[]): PlacedRun[] {
  return agents.flatMap((worker) => {
    const { run: id, ticket = id, workstream = null, thread = null, repository = null, studio: directory } = worker.labels;
    if (id === undefined || ticket === undefined || directory !== studio.studio.directory) return [];
    const title = studio.titles.tickets[ticket] ?? ticket;
    return [{ studio, workstream, thread, run: { id, ticket, title, repository, host: null, worker, state: workStateOf(worker) } }];
  });
}

function threadOf(agent: ListedAgent, studios: readonly KnownStudio[]): PlacedThread | null {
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
  const { studio, workstream } = place;
  const title = agent.title || (leased ?? held[0])?.ticket.title || agent.provider;
  return { studio, workstream, thread: { agent, title, state: workStateOf(agent), runs: [] } };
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
