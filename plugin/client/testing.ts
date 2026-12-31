import type { Labels } from "../shared/labels.ts";
import { IDLE } from "../shared/testing.ts";
import type { ListedAgent } from "./agents.ts";

export function agent(id: string, labels: Labels = {}, changes: Partial<ListedAgent> = {}): ListedAgent {
  const ref = { kind: "agent", key: `host/${id}`, hostId: "host", id } as const;
  return { ...IDLE, ref, title: `Agent ${id}`, provider: "claude", labels, ...changes };
}
