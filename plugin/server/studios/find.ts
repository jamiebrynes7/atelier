import { stat } from "node:fs/promises";
import path from "node:path";
import type { Studio } from "../../shared/studios.ts";

const CONFIG = "atelier.toml";

interface Project {
  projectRootPath: string;
  projectDisplayName: string;
  projectCustomName?: string | null;
}

export async function studiosAmong(projects: readonly Project[]): Promise<Studio[]> {
  const found = await Promise.all(projects.map(async (project) => ((await isStudio(project.projectRootPath)) ? [studioOf(project)] : [])));
  return found.flat().sort((a, b) => a.name.localeCompare(b.name) || a.directory.localeCompare(b.directory));
}

async function isStudio(directory: string): Promise<boolean> {
  const config = await stat(path.join(directory, CONFIG)).catch(() => undefined);
  return config?.isFile() ?? false;
}

function studioOf({ projectRootPath, projectDisplayName, projectCustomName }: Project): Studio {
  return { directory: projectRootPath, name: projectCustomName ?? projectDisplayName };
}
