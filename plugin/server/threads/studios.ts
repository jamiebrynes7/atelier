import type { PluginHookContext } from "@getpaseo/plugin/server";
import type { Labels } from "../../shared/labels.ts";
import type { Overview } from "../../shared/studios.ts";
import { studiosAmong } from "../studios/find.ts";
import { overviewOf } from "../studios/overview.ts";

export type Paseo = PluginHookContext["paseo"];

export interface ReadStudio {
  directory: string;
  overview: Overview;
}

export async function readStudios(paseo: Paseo, labelled: readonly Labels[]): Promise<ReadStudio[]> {
  const directories = new Set([...labelled.flatMap(({ studio }) => studio ?? []), ...(await listedStudios(paseo))]);
  return (await Promise.all([...directories].map(readStudio))).flat();
}

async function listedStudios(paseo: Paseo): Promise<string[]> {
  try {
    const { projects } = await paseo.projects.list();
    return (await studiosAmong(projects)).map(({ directory }) => directory);
  } catch (error) {
    console.error("atelier: could not look for studios among the projects", error);
    return [];
  }
}

async function readStudio(directory: string): Promise<ReadStudio[]> {
  const answer = await overviewOf(directory);
  if (answer.status === "read") return [{ directory, overview: answer.value }];
  console.error(`atelier: could not ask the studio ${directory} what its threads hold: ${answer.error}`);
  return [];
}
