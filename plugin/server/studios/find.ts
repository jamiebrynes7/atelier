import { realpath, stat } from "node:fs/promises";
import path from "node:path";
import type { Studio } from "../../shared/studios.ts";

const CONFIG = "atelier.toml";

interface Project {
  projectRootPath: string;
  projectDisplayName: string;
  projectCustomName?: string | null;
}

export async function studiosAmong(projects: readonly Project[]): Promise<Studio[]> {
  const found = await Promise.all(projects.map(async (project) => ((await isStudio(project.projectRootPath)) ? [await studioOf(project)] : [])));
  const byDirectory = new Map(found.flat().map((studio) => [studio.directory, studio]));
  return [...byDirectory.values()].sort((a, b) => a.name.localeCompare(b.name) || a.directory.localeCompare(b.directory));
}

async function isStudio(directory: string): Promise<boolean> {
  const config = await stat(path.join(directory, CONFIG)).catch(() => undefined);
  return config?.isFile() ?? false;
}

async function studioOf({ projectRootPath, projectDisplayName, projectCustomName }: Project): Promise<Studio> {
  return { directory: await realpath(projectRootPath), name: projectCustomName ?? projectDisplayName };
}
