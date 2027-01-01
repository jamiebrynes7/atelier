import { randomBytes } from "node:crypto";
import path from "node:path";
import type { PluginServerContext } from "@getpaseo/plugin/server";
import { messageOf } from "../errors.ts";

const CREATED_ALL_THE_SAME = "Projectless workspaces require a newer client";

type Host = Pick<PluginServerContext, "paseo" | "dataDir">;
type WorkspaceReference = Exclude<Parameters<Host["paseo"]["workspaces"]["ref"]>[0], string>;

export function newWorkspaceId(): string {
  return `wks_${randomBytes(8).toString("hex")}`;
}

export async function createHiddenWorkspace({ paseo, dataDir }: Host, workspaceId: string, title: string) {
  try {
    return await paseo.workspaces.create({ workspaceId, source: { kind: "managed_directory" }, background: true, title });
  } catch (cause) {
    if (!messageOf(cause).includes(CREATED_ALL_THE_SAME)) throw cause;
    const workspaceDirectory = path.join(dataDir, "..", "..", "workspaces", workspaceId);
    return paseo.workspaces.ref({ id: workspaceId, workspaceDirectory } as WorkspaceReference);
  }
}
