import type { AgentToolContext, PluginServerContext } from "@getpaseo/plugin/server";
import { type Notes, notesIn } from "../../shared/notes.ts";
import { noteTurns, type ReadTurn } from "./turns.ts";

type Handler = (payload: object, context: object) => Promise<void>;

export const TURN = "turn-2";

export const call = (input: object, changes: object = {}, turnId: string | null = TURN) => ({
  turnId,
  item: { type: "tool_call", name: "mcp__paseo__set_status", status: "completed", detail: { type: "unknown", input: { summary: "x", ...input } }, ...changes },
});

const SNAPSHOT = {
  title: "Import",
  status: "idle",
  requiresAttention: true,
  attentionReason: "finished",
  backgroundWork: { count: 0 },
  pendingPermissions: [],
  labels: {},
  createdAt: "2026-12-30T10:00:00.000Z",
};

export class FakePaseo {
  subagents: { status: string }[] | null = [];
  entries: object[] | null = [];
  olderPages: (object[] | null)[] = [];
  refusesMetadata = false;
  snapshot: object | null = {};
  projects: { projectRootPath: string; projectDisplayName: string }[] = [];
  isUnread = true;
  refusesClearing = false;
  #metadata: Record<string, unknown> = {};

  get notes(): Notes {
    return notesIn(this.#metadata);
  }

  async *#pages() {
    yield { entries: read(this.entries) };
    for (const entries of this.olderPages) yield { entries: read(entries) };
  }

  readonly api = {
    projects: { list: async () => ({ projects: this.projects }) },
    agents: {
      ref: () => ({
        setMetadata: async (patch: Record<string, unknown>) => {
          if (this.refusesMetadata) throw new Error("no such agent");
          const kept = Object.entries({ ...this.#metadata, ...patch }).filter(([, value]) => value !== null);
          this.#metadata = Object.fromEntries(kept);
        },
        refresh: async () => this.snapshot && { agent: { ...SNAPSHOT, metadata: this.#metadata, ...this.snapshot } },
        clearAttention: async () => {
          if (this.refusesClearing) throw new Error("the host doesn't answer");
          this.isUnread = false;
        },
        providerSubagents: { list: async () => ({ subagents: read(this.subagents) }) },
        timeline: { pages: () => this.#pages() },
      }),
    },
  } as unknown as AgentToolContext["paseo"];
}

function read<Value>(value: Value | null): Value {
  if (value === null) throw new Error("the host doesn't answer");
  return value;
}

interface Watched {
  agent?: object;
  whenRead?: (turn: ReadTurn) => Promise<void>;
}

export function turnsOf(paseo: FakePaseo, { agent = { id: "a", background: false }, whenRead = async () => {} }: Watched = {}) {
  const hooks = new Map<string, Handler>();
  const addHook = (name: string, handler: Handler) => {
    hooks.set(name, handler);
    return () => hooks.delete(name);
  };
  const stop = noteTurns({ addHook } as unknown as PluginServerContext, whenRead);
  const run = (name: string) => (turnId: string | null = TURN, outcome: object = { kind: "completed" }) =>
    hooks.get(name)!({ agent, turnId, outcome }, { paseo: paseo.api });
  return { hooks, stop, start: run("agent.turn.before"), end: run("agent.turn.after") };
}
