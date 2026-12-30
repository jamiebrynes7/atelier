import type { AgentToolContext } from "@getpaseo/plugin/server";
import { type Notes, notesIn } from "../../shared/notes.ts";

export class FakePaseo {
  subagents: { status: string }[] | null = [];
  entries: object[] | null = [];
  refusesMetadata = false;
  #metadata: Record<string, unknown> = {};

  get notes(): Notes {
    return notesIn(this.#metadata);
  }

  readonly api = {
    agents: {
      ref: () => ({
        setMetadata: async (patch: Record<string, unknown>) => {
          if (this.refusesMetadata) throw new Error("no such agent");
          const kept = Object.entries({ ...this.#metadata, ...patch }).filter(([, value]) => value !== null);
          this.#metadata = Object.fromEntries(kept);
        },
        providerSubagents: { list: async () => ({ subagents: read(this.subagents) }) },
        timeline: { refetch: async () => ({ entries: read(this.entries) }) },
      }),
    },
  } as unknown as AgentToolContext["paseo"];
}

function read<Value>(value: Value | null): Value {
  if (value === null) throw new Error("the host doesn't answer");
  return value;
}
