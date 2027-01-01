import type { AgentToolDefinition, PluginHookPayload, PluginServerContext } from "@getpaseo/plugin/server";
import { EventEmitter, once } from "node:events";
import type { TestContext } from "node:test";
import { writeFile } from "node:fs/promises";
import contribute from "../../index.server.ts";
import contract from "../../contract.json" with { type: "json" };
import type { Outcome } from "../../shared/capture.ts";
import { FakeStudio, type Failure } from "../studios/testing.ts";
import { call } from "../tools/testing.ts";

type Opened = PluginHookPayload<"agent.open.before">["request"];
type Hook = (payload: { request: Opened }) => Promise<Opened>;
type Handler = (input: object, context: object) => unknown;
type Agent = (agent: { file(input?: object): ReturnType<typeof call>; prompt: string }) => Promise<{ error?: string } | void>;
type Config = { provider: string; modeId?: string; options?: { extraArgs?: Record<string, string | null> }; toolPolicy: object };

export const WRITTEN = { title: "Retry uploads", description: "Uploads are retried.", kind: "rollout", repositories: ["nimbus"] };

const CAPABILITIES = { tools: true, disabledTools: [], appendSystemPrompt: true, mcpServers: true };

export class FakeHost {
  readonly studio: FakeStudio;
  projects: { projectRootPath: string; projectDisplayName: string }[];
  agent: Agent = async ({ file }) => void (await file());
  refusesToOpen: string | null = null;
  creatingWorkspaces: "works" | "fails for plugins" | "fails" = "fails for plugins";
  readonly stop: () => Promise<void>;
  readonly workspaces = new Map<string, "open" | "archived">();
  readonly created: { background: boolean; config: Config; tools: AgentToolDefinition[] }[] = [];
  private readonly handlers = new Map<string, Handler>();
  private readonly hooks: Hook[] = [];
  private readonly archiving = new Map<string, EventEmitter>();

  constructor(studio: FakeStudio) {
    this.studio = studio;
    this.projects = [{ projectRootPath: studio.root, projectDisplayName: "Work" }];
    this.stop = contribute(this.server);
  }

  static async create(t: TestContext, answers: Record<string, object | Failure> = {}): Promise<FakeHost> {
    const studio = await FakeStudio.create(t);
    await writeFile(studio.path(contract.studio), "");
    const { settings, kinds, repositories, added } = contract.capture;
    await studio.answer({
      "studio show": settings[1]!.printed,
      "kind list": kinds,
      "repository list": repositories,
      "ticket add": added,
      ...answers,
    });
    return new FakeHost(studio);
  }

  async start(text: string): Promise<string> {
    const { id } = (await this.handlers.get("capture.start")!({ text }, {})) as { id: string };
    return id;
  }

  async outcome(id: string): Promise<Outcome> {
    const pushed: Outcome[] = [];
    await this.handlers.get("capture.outcome")!({ id }, { push: (outcome: Outcome) => pushed.push(outcome) });
    return pushed[0]!;
  }

  async capture(text: string): Promise<Outcome> {
    return this.outcome(await this.start(text));
  }

  async added(): Promise<string[][]> {
    return (await this.studio.argumentsOfCalls()).filter(([command, action]) => command === "ticket" && action === "add");
  }

  private workspace(id: string) {
    const create = async ({ background, labels, config }: { background: boolean; labels: Record<string, string>; config: Config }) => {
      if (this.refusesToOpen !== null) throw new Error(this.refusesToOpen);
      let opened = { provider: config.provider, reason: "create", purpose: "interactive", labels, capabilities: CAPABILITIES, tools: [] } as unknown as Opened;
      for (const hook of this.hooks) opened = await hook({ request: opened });
      const tools = opened.tools as AgentToolDefinition[];
      this.created.push({ background, config, tools });
      let finished: Promise<{ error?: string } | void>;
      return {
        send: async (prompt: string) => {
          const working = this.agent({ prompt, file: (input = WRITTEN) => call(tools[0]!, input) });
          finished = Promise.race([working, once(this.archiving.get(id)!, "archived").then(() => ({ error: "archived" }))]);
        },
        waitForFinish: async () => (await finished) ?? {},
      };
    };
    return { id, agents: { create } };
  }

  private get server(): PluginServerContext {
    return {
      dataDir: "/paseo/plugin-data/atelier",
      handle: ({ name }: { name: string }, handler: Handler) => void this.handlers.set(name, handler),
      addHook: (name: string, hook: Hook) => {
        if (name === "agent.open.before") this.hooks.push(hook);
        return () => {};
      },
      paseo: {
        projects: { list: async () => ({ projects: this.projects }) },
        providers: { snapshot: async () => ({ entries: [{ provider: "my-claude", extends: "claude" }, { provider: "pi" }] }) },
        workspaces: {
          create: async ({ workspaceId }: { workspaceId: string }) => {
            if (this.creatingWorkspaces === "fails") throw new Error("the disk is full");
            this.workspaces.set(workspaceId, "open");
            this.archiving.set(workspaceId, new EventEmitter());
            if (this.creatingWorkspaces === "fails for plugins") throw new Error("Projectless workspaces require a newer client");
            return this.workspace(workspaceId);
          },
          ref: ({ id, workspaceDirectory }: { id: string; workspaceDirectory: string }) => {
            if (workspaceDirectory !== `/paseo/workspaces/${id}`) throw new Error(`no such directory: ${workspaceDirectory}`);
            return this.workspace(id);
          },
          archive: async (id: string) => {
            if (!this.workspaces.has(id)) throw new Error("Workspace not found");
            this.workspaces.set(id, "archived");
            this.archiving.get(id)?.emit("archived");
            return { archivedAt: "2027-01-01T00:00:00Z", error: null };
          },
        },
      },
    } as unknown as PluginServerContext;
  }
}
