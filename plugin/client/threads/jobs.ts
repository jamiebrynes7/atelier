import type { PluginClientContext } from "@getpaseo/plugin/client";
import { type Job, type JobOutcome, outcomeOfJob, startJob } from "../../shared/threads.ts";
import { finished, LostContact } from "../long-work.ts";
import { plain, type Told, toldBy } from "./told.ts";

export interface Notice {
  text: string;
  tone: "info" | "error";
}

export interface Stopping {
  directory: string;
  thread: string;
  title: string;
  runs: readonly { id: string; title: string }[];
  phase: { name: "asking" } | { name: "stopping" } | { name: "told"; told: Told };
  isOpen: boolean;
}

export interface Shown {
  stopping: Stopping | null;
  notices: readonly Notice[];
  busy: ReadonlyMap<string, Job["kind"]>;
}

export type Subject = { thread: string } | { directory: string; ticket: string };

export type OtherJob = Exclude<Job, { kind: "stop" }>;

const WORK = { start: startJob, outcome: outcomeOfJob };

const SAYS: Record<OtherJob["kind"], { started(title: string): string; failed(title: string, reason: string): string; unknown(title: string, reason: string): string }> = {
  "hand over": {
    started: (title) => `Handing “${title}” over to a new thread`,
    failed: (title, reason) => `“${title}” could not be handed over: ${reason}`,
    unknown: (title, reason) => `It is not known whether “${title}” was handed over, but the sidebar shows it once it is: ${reason}`,
  },
  "start thread": {
    started: (title) => `Starting a new thread for “${title}”`,
    failed: (title, reason) => `No new thread was started for “${title}”: ${reason}`,
    unknown: (title, reason) => `It is not known whether “${title}” got a new thread, but the sidebar shows it once it has: ${reason}`,
  },
};

export class ThreadJobs {
  private shown: Shown = { stopping: null, notices: [], busy: new Map() };
  private readonly listeners = new Set<() => void>();
  private readonly client: Pick<PluginClientContext, "rpc" | "subscribe">;

  constructor(client: Pick<PluginClientContext, "rpc" | "subscribe">) {
    this.client = client;
  }

  readonly subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };

  readonly current = () => this.shown;

  readonly busyWith = (subject: Subject) => this.shown.busy.get(keyOf(subject)) ?? null;

  async start(job: OtherJob, title: string): Promise<void> {
    if (this.isBusy(job)) return;
    const says = SAYS[job.kind];
    this.notify({ text: says.started(title), tone: "info" });
    const outcome = await this.carryOut(job);
    if (outcome.status === "failed" || outcome.status === "unknown") this.notify({ text: says[outcome.status](title, plain(outcome.reason)), tone: "error" });
  }

  askToStop(about: Omit<Stopping, "phase" | "isOpen">): void {
    const { stopping } = this.shown;
    if (stopping?.phase.name !== "stopping") this.show({ stopping: { ...about, phase: { name: "asking" }, isOpen: true } });
    else this.notify({ text: `The work of “${stopping.title}” is still being stopped`, tone: "info" });
  }

  async stop(): Promise<void> {
    const { stopping } = this.shown;
    if (!stopping || stopping.phase.name === "stopping") return;
    const { directory, thread } = stopping;
    const job: Job = { kind: "stop", directory, thread };
    if (this.isBusy(job)) return;
    this.show({ stopping: { ...stopping, phase: { name: "stopping" } } });
    const told = toldBy(await this.carryOut(job));
    this.show({ stopping: told && { ...stopping, phase: { name: "told", told }, isOpen: true } });
  }

  closeDialog(): void {
    const { stopping } = this.shown;
    if (stopping) this.show({ stopping: stopping.phase.name === "stopping" ? { ...stopping, isOpen: false } : null });
  }

  notify(notice: Notice): void {
    this.show({ notices: [...this.shown.notices, notice] });
  }

  takeNotices(): readonly Notice[] {
    const { notices } = this.shown;
    if (notices.length > 0) this.show({ notices: [] });
    return notices;
  }

  private isBusy(job: Job): boolean {
    return this.shown.busy.has(keyOf(job));
  }

  private async carryOut(job: Job): Promise<JobOutcome> {
    this.show({ busy: new Map(this.shown.busy).set(keyOf(job), job.kind) });
    try {
      return await finished(this.client, WORK, job);
    } catch (cause) {
      return { status: cause instanceof LostContact ? "unknown" : "failed", reason: cause instanceof Error ? cause.message : String(cause) };
    } finally {
      const busy = new Map(this.shown.busy);
      busy.delete(keyOf(job));
      this.show({ busy });
    }
  }

  private show(changes: Partial<Shown>): void {
    this.shown = { ...this.shown, ...changes };
    for (const listener of this.listeners) listener();
  }
}

function keyOf(subject: Subject): string {
  return "thread" in subject ? subject.thread : JSON.stringify([subject.directory, subject.ticket]);
}
