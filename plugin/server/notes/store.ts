import type { AgentToolContext } from "@getpaseo/plugin/server";
import { metadataOf, type Notes } from "../../shared/notes.ts";

export async function storeNotes(paseo: AgentToolContext["paseo"], agent: { id: string }, changes: Partial<Notes>): Promise<void> {
  try {
    await paseo.agents.ref(agent.id).setMetadata(metadataOf(changes));
  } catch (error) {
    console.error(`atelier: could not store ${Object.keys(changes).join(" and ")} of the agent ${agent.id}`, error);
  }
}
