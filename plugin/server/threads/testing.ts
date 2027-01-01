import type { PluginArchiveWarning, PluginServerContext } from "@getpaseo/plugin/server";
import { writeFile } from "node:fs/promises";
import type { TestContext } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import type { Overview } from "../../shared/studios.ts";
import type { Job, JobOutcome } from "../../shared/threads.ts";
import { type Failure, FakeStudio } from "../studios/testing.ts";
import { serveThreads } from "./index.ts";

type Called = (input: object, context: object) => Promise<unknown>;

export interface FakeAgent {
  id: string;
  labels?: Record<string, string>;
  title?: string;
  workspaceId?: string;
  background?: boolean;
  metadata?: object;
}

const NOTHING_RECONCILED = { corrected: [], findings: [], unchecked: [], failed: [], being_replaced: [], not_replaced: [] };

export const TICKET = { id: "t-1", title: "Parse epics" };
export const LEASE = { thread: "a", ticket: TICKET, workstream: null };
export const RUN = { id: "t-1-01", ticket: TICKET, workstream: null, thread: "a", worker: "w", repository: "site", host: "local", stage: "working" } as const;

export class FakeThreads {
  readonly studio: FakeStudio;
  readonly stop: () => void;
  agents: FakeAgent[] = [];
  listingFails = false;
  projectsFail = false;
  private readonly called = new Map<string, Called>();

  constructor(studio: FakeStudio) {
    this.studio = studio;
    const add = (name: string, handler: Called) => {
      this.called.set(name, handler);
      return () => void this.called.delete(name);
    };
    const handle = ({ name }: { name: string }, handler: Called) => void add(name, handler);
    this.stop = serveThreads({ handle, addHook: add } as unknown as PluginServerContext);
  }

  static async create(t: TestContext): Promise<FakeThreads> {
    const studio = await FakeStudio.create(t);
    await writeFile(studio.path(contract.studio), "");
    return new FakeThreads(studio);
  }

  get label(): Record<string, string> {
    return { "atelier.studio": this.studio.root };
  }

  get hooks(): string[] {
    return [...this.called.keys()].filter((name) => /\.(before|after)$/.test(name));
  }

  answer({ overview = {}, reconciled = {}, ...others }: { overview?: Partial<Overview> | Failure; reconciled?: object; [command: string]: object | undefined }) {
    const empty: Overview = { workstreams: [], leases: [], runs: [], inbox_drafts: 0 };
    return this.studio.answer({
      "overview --json": "fails" in overview ? overview : { ...empty, ...overview },
      "reconcile --json": "fails" in reconciled ? (reconciled as Failure) : { ...NOTHING_RECONCILED, ...reconciled },
      ...(others as Record<string, object>),
    });
  }

  async carryOut(job: Job): Promise<JobOutcome> {
    return this.outcomeOf((await this.called.get("threads.start_job")!(job, {})) as { id: string });
  }

  async outcomeOf(started: { id: string }): Promise<JobOutcome> {
    const pushed: JobOutcome[] = [];
    await this.called.get("threads.job_outcome")!(started, { push: (outcome: JobOutcome) => pushed.push(outcome) });
    return pushed[0]!;
  }

  archived(agent: FakeAgent): Promise<unknown> {
    this.agents.push(agent);
    return this.called.get("agent.archive.after")!({ agent: { background: false, ...agent } }, { paseo: this.api });
  }

  async warnings(workspace: string): Promise<PluginArchiveWarning[]> {
    const checked = await this.called.get("workspace.archive.before")!({ workspace: { id: workspace } }, { paseo: this.api });
    return (checked as { warnings: PluginArchiveWarning[] }).warnings;
  }

  async reconciles(): Promise<number> {
    return (await this.studio.calls()).filter((call) => call.startsWith("reconcile")).length;
  }

  private readonly api = {
    projects: {
      list: async () => {
        if (this.projectsFail) throw new Error("the host doesn't answer");
        return { projects: [{ projectRootPath: this.studio.root, projectDisplayName: "Work" }] };
      },
    },
    agents: {
      ref: (id: string) => ({
        refresh: async () => {
          const agent = this.agents.find((agent) => agent.id === id);
          return agent ? { agent: { labels: {}, ...agent } } : null;
        },
      }),
      list: async ({ filter: { workspaceId }, page: { cursor = "0" } }: { filter: { workspaceId: string }; page: { cursor?: string } }) => {
        if (this.listingFails) throw new Error("the host doesn't answer");
        const all = this.agents.filter((agent) => agent.workspaceId === workspaceId);
        const at = Number(cursor);
        const entries = all.slice(at, at + 1).map((agent) => ({ agent: { labels: {}, metadata: {}, title: null, ...agent } }));
        return { entries, pageInfo: { nextCursor: at + 1 < all.length ? String(at + 1) : null } };
      },
    },
  };
}
