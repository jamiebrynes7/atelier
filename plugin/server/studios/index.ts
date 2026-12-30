import type { PluginServerContext } from "@getpaseo/plugin/server";
import { listStudios, readOverview } from "../../shared/studios.ts";
import { studiosAmong } from "./find.ts";
import { overviewOf } from "./overview.ts";

export function serveStudios(server: PluginServerContext) {
  server.handle(listStudios, async (_input, { paseo }) => studiosAmong((await paseo.projects.list()).projects));
  server.handle(readOverview, ({ directory }) => overviewOf(directory));
}
