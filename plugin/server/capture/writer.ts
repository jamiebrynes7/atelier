import { randomUUID } from "node:crypto";
import type { AgentToolDefinition, PluginServerContext } from "@getpaseo/plugin/server";
import { withTools } from "../tools/index.ts";
import { messageOf } from "../errors.ts";
import { CAPTURE_TOOL } from "./tool.ts";
import { createHiddenWorkspace, newWorkspaceId } from "./workspace.ts";

export const CAPTURE_LABEL = "atelier-capture";

type Host = Pick<PluginServerContext, "paseo" | "dataDir" | "addHook">;
type Workspace = Awaited<ReturnType<typeof createHiddenWorkspace>>;
type Restriction = Pick<Parameters<Workspace["agents"]["create"]>[0]["config"], "modeId" | "options">;

const TITLE = "Write up an idea";

const RESTRICTIONS = new Map<string, Restriction>([
  [
    "claude",
    {
      modeId: "default",
      options: {
        extraArgs: {
          tools: "",
          "strict-mcp-config": null,
          settings: JSON.stringify({
            disableAllHooks: true,
            claudeMdExcludes: ["**/CLAUDE.md", "**/CLAUDE.local.md", "**/.claude/rules/**"],
            permissions: { ask: ["mcp__paseo"] },
          }),
        },
      },
    },
  ],
  ["codex", { options: { sandbox_mode: "read-only", approval_policy: "on-request", web_search: "disabled" } }],
  ["opencode", { options: { permission: "deny" } }],
]);

export interface Model {
  provider: string;
  model: string | null;
}

export class Writers {
  private readonly host: Host;
  private readonly removeHook: ReturnType<Host["addHook"]>;
  private readonly working = new Map<string, Writer>();
  private isStopped = false;

  constructor(host: Host) {
    this.host = host;
    this.removeHook = host.addHook("agent.open.before", async ({ request: opened }) => {
      const writer = opened.purpose === "interactive" && this.working.get(opened.labels[CAPTURE_LABEL] ?? "");
      return writer ? withTools(opened, [writer.tool]) : opened;
    });
  }

  start(model: Model, tool: AgentToolDefinition, prompt: string): Writer {
    if (this.isStopped) throw new Error("The plugin was stopped");
    const writer = new Writer(this.host, model, tool, prompt);
    this.working.set(writer.mark, writer);
    return writer;
  }

  async discard(writer: Writer): Promise<void> {
    await writer.archive();
    this.working.delete(writer.mark);
  }

  async stop(): Promise<void> {
    this.isStopped = true;
    await Promise.all([...this.working.values()].map((writer) => this.discard(writer)));
    await this.removeHook();
  }
}

class Writer {
  readonly mark = randomUUID();
  readonly tool: AgentToolDefinition;
  readonly ended: Promise<string>;
  private readonly host: Host;
  private readonly workspaceId = newWorkspaceId();
  private readonly opened: ReturnType<Writer["open"]>;
  private hasWorkspace = false;
  private archiving: Promise<void> | undefined;

  constructor(host: Host, model: Model, tool: AgentToolDefinition, prompt: string) {
    this.host = host;
    this.tool = tool;
    this.opened = this.open(model);
    this.ended = this.work(prompt).then(
      ({ error }) => (error ? `The agent failed: ${error}` : "The agent ended without filing the idea"),
      (cause) => `The agent failed: ${messageOf(cause)}`,
    );
  }

  archive(): Promise<void> {
    this.archiving ??= this.archiveOnceOpened();
    return this.archiving;
  }

  private async archiveOnceOpened(): Promise<void> {
    await this.opened.catch(() => {});
    if (!this.hasWorkspace) return;
    try {
      const { archivedAt, error } = await this.host.paseo.workspaces.archive(this.workspaceId, { force: true });
      if (archivedAt === null) throw new Error(error ?? "Paseo refused");
    } catch (cause) {
      console.error(`atelier: could not archive the workspace ${this.workspaceId} of a captured idea`, cause);
    }
  }

  private async work(prompt: string) {
    const agent = await this.opened;
    await agent.send(prompt);
    return agent.waitForFinish();
  }

  private async open(model: Model) {
    const config = await this.configOf(model);
    const workspace = await createHiddenWorkspace(this.host, this.workspaceId, TITLE);
    this.hasWorkspace = true;
    return workspace.agents.create({ background: true, title: TITLE, labels: { [CAPTURE_LABEL]: this.mark }, config });
  }

  private async configOf({ provider, model }: Model) {
    return {
      ...RESTRICTIONS.get(await this.familyOf(provider)),
      provider: `${provider}/${model ?? "default"}`,
      toolPolicy: { preapproved: [{ kind: "mcp" as const, server: "paseo", tool: CAPTURE_TOOL }], unmatched: "deny" as const },
    };
  }

  private async familyOf(provider: string): Promise<string> {
    if (RESTRICTIONS.has(provider)) return provider;
    const { entries } = await this.host.paseo.providers.snapshot();
    return entries.find((entry) => entry.provider === provider)?.extends ?? provider;
  }
}
