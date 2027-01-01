import type { PluginArchiveWarning } from "@getpaseo/plugin/server";
import { labelsIn } from "../../shared/labels.ts";
import { notesIn } from "../../shared/notes.ts";
import { type Overview, unfinishedRunsOf } from "../../shared/studios.ts";
import { type Paseo, readStudios } from "./studios.ts";

const PAGE = 200;

type Listed = Awaited<ReturnType<Paseo["agents"]["list"]>>["entries"][number]["agent"];

export async function warningsFor(workspace: string, paseo: Paseo): Promise<PluginArchiveWarning[]> {
  try {
    const agents = await agentsIn(workspace, paseo);
    if (agents.length === 0) return [];
    const studios = await readStudios(paseo, agents.map(({ labels }) => labelsIn(labels)));
    return agents.flatMap((agent) => {
      const warn = labelsIn(agent.labels).run === undefined ? aboutThread : aboutWorker;
      return studios.flatMap(({ overview }) => warn(agent, overview));
    });
  } catch (error) {
    console.error(`atelier: could not check whether the workspace ${workspace} is still needed`, error);
    return [];
  }
}

async function agentsIn(workspaceId: string, paseo: Paseo): Promise<Listed[]> {
  const agents: Listed[] = [];
  let cursor: string | undefined;
  do {
    const { entries, pageInfo } = await paseo.agents.list({ filter: { workspaceId }, page: { limit: PAGE, cursor } });
    agents.push(...entries.map(({ agent }) => agent));
    cursor = pageInfo.nextCursor ?? undefined;
  } while (cursor !== undefined);
  return agents;
}

function aboutThread({ id, title }: Listed, overview: Overview): PluginArchiveWarning[] {
  const count = unfinishedRunsOf(id, overview).length;
  if (count === 0) return [];
  const runs = count === 1 ? "1 unfinished run" : `${count} unfinished runs`;
  return [{ code: "atelier.unfinished_runs", message: `The thread "${title ?? id}" has ${runs}. A new thread will take over.` }];
}

function aboutWorker({ id, metadata = {} }: Listed, { runs }: Overview): PluginArchiveWarning[] {
  const run = runs.find(({ worker }) => worker === id);
  if (run?.stage !== "working" || notesIn(metadata).report !== null) return [];
  return [{ code: "atelier.unreported_worker", message: `The worker on "${run.ticket.title}" has not reported yet, and archiving stops it.` }];
}
