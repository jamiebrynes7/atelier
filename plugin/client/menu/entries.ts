import type { Job } from "../../shared/threads.ts";
import type { Groups, KnownStudio, Run, Section, Thread } from "../grouping.ts";
import type { Threadless } from "../threadless.ts";
import type { OtherJob, Subject } from "../threads/jobs.ts";

export type Target =
  | { kind: "thread"; key: string }
  | { kind: "section"; directory: string; workstream: string | null }
  | { kind: "threadless"; directory: string; ticket: string };

export type Action =
  | { kind: "archive"; threads: readonly Thread[] }
  | { kind: "ask to stop"; directory: string; thread: Thread; runs: readonly Run[] }
  | { kind: "start job"; job: OtherJob; title: string };

export interface Entry {
  label: string;
  icon: "Archive" | "ArrowRightLeft" | "CircleStop" | "MessageSquarePlus" | null;
  tone: "plain" | "danger";
  action: Action | null;
}

type BusyWith = (subject: Subject) => Job["kind"] | null;
type Known = Pick<KnownStudio, "studio" | "overview" | "isPending">;

const BUSY: Record<Job["kind"], string> = {
  "hand over": "Being handed over…",
  stop: "Its work is being stopped…",
  "start thread": "A new thread is being started…",
};

export function entriesFor(target: Target, { studios }: Groups<KnownStudio>, threadless: readonly Threadless[], busyWith: BusyWith): Entry[] {
  if (target.kind === "threadless") {
    const run = threadless.find(({ directory, ticket }) => directory === target.directory && ticket === target.ticket);
    return run ? entriesWithoutThread(run, busyWith) : [];
  }
  for (const { of, workstreams, inbox } of studios) {
    const sections = [...workstreams, { ...inbox, id: null }];
    if (target.kind === "section") {
      const section = of.studio.directory === target.directory && sections.find(({ id }) => id === target.workstream);
      if (section) return entriesOfSection(section, of);
    } else {
      const thread = sections.flatMap(({ threads }) => threads).find(({ agent }) => agent.ref.key === target.key);
      if (thread) return entriesOfThread(thread, of, busyWith);
    }
  }
  return [];
}

function entriesOfThread(thread: Thread, studio: Known, busyWith: BusyWith): Entry[] {
  const unsure = unlessKnown(studio);
  if (unsure) return [unsure];
  const { agent, title } = thread;
  const job = busyWith({ thread: agent.ref.id });
  if (job) return [disabled(BUSY[job])];
  const unfinished = thread.runs.filter(({ isUnfinished }) => isUnfinished);
  const directory = unfinished[0]?.directory ?? studio.studio.directory;
  const runs = unfinished.filter((run) => run.directory === directory);
  if (runs.length === 0) {
    const isInTurn = agent.status === "running" || agent.status === "initializing";
    return [entry(isInTurn ? "Interrupt and archive" : "Archive", "Archive", { kind: "archive", threads: [thread] })];
  }
  return [
    entry("Hand over", "ArrowRightLeft", { kind: "start job", job: { kind: "hand over", directory, thread: agent.ref.id }, title }),
    { ...entry("Stop the work…", "CircleStop", { kind: "ask to stop", directory, thread, runs }), tone: "danger" },
  ];
}

function entriesOfSection({ threads }: Section, studio: Known): Entry[] {
  const unsure = unlessKnown(studio);
  if (unsure) return [unsure];
  const finished = threads.filter(({ isFinished }) => isFinished);
  if (finished.length === 0) return [disabled("No finished threads")];
  const count = finished.length === 1 ? "1 finished thread" : `${finished.length} finished threads`;
  return [entry(`Archive ${count}`, "Archive", { kind: "archive", threads: finished })];
}

function entriesWithoutThread({ directory, ticket, title }: Threadless, busyWith: BusyWith): Entry[] {
  const job = busyWith({ directory, ticket });
  if (job) return [disabled(BUSY[job])];
  return [entry("Start a new thread", "MessageSquarePlus", { kind: "start job", job: { kind: "start thread", directory, ticket }, title })];
}

function unlessKnown({ overview, isPending }: Known): Entry | null {
  if (overview !== null) return null;
  return disabled(isPending ? "Reading the studio…" : "The studio can't be read");
}

function entry(label: string, icon: Entry["icon"], action: Action): Entry {
  return { label, icon, tone: "plain", action };
}

function disabled(label: string): Entry {
  return { label, icon: null, tone: "plain", action: null };
}
