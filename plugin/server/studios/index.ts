import type { PluginServerContext } from "@getpaseo/plugin/server";
import { countDrafts, listStudios } from "../../shared/studios.ts";
import { draftsIn } from "./drafts.ts";
import { studiosAmong } from "./find.ts";

export function serveStudios(server: PluginServerContext) {
  server.handle(listStudios, async (_input, { paseo }) => studiosAmong((await paseo.projects.list()).projects));
  server.handle(countDrafts, ({ directory }) => draftsIn(directory));
}
