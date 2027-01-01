import type { PluginHookPayload } from "@getpaseo/plugin/server";
import { labelsIn } from "../../shared/labels.ts";
import { messageOf } from "../errors.ts";
import { reconcile } from "./reconciling.ts";
import { type Paseo, readStudios } from "./studios.ts";

type Archived = PluginHookPayload<"agent.archive.after">["agent"];

export async function lookAfterTicketsOf({ id, background }: Archived, paseo: Paseo): Promise<void> {
  if (background) return;
  try {
    const found = await paseo.agents.ref(id).refresh();
    const labels = labelsIn(found?.agent.labels ?? {});
    if (labels.run !== undefined) return;
    const studios = await readStudios(paseo, [labels]);
    const holding = studios.filter(({ overview }) => overview.leases.some(({ thread }) => thread === id));
    await Promise.all(holding.map(({ directory }) => reconcileAfter(id, directory)));
  } catch (error) {
    console.error(`atelier: could not look after the tickets of the archived thread ${id}`, error);
  }
}

async function reconcileAfter(thread: string, directory: string): Promise<void> {
  const trouble = await reconcile(directory).then((ended) => ended.trouble, messageOf);
  if (trouble !== null) console.error(`atelier: after the thread ${thread} was archived, not everything could be reconciled in ${directory}: ${trouble}`);
}
