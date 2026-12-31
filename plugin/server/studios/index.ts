import type { PluginServerContext } from "@getpaseo/plugin/server";
import { locateTicket, readHistory, readRun } from "../../shared/history.ts";
import { listStudios, readOverview } from "../../shared/studios.ts";
import { studiosAmong } from "./find.ts";
import { fileOf, historyOf, runOf } from "./history.ts";
import { overviewOf } from "./overview.ts";

export function serveStudios(server: PluginServerContext) {
  server.handle(listStudios, async (_input, { paseo }) => studiosAmong((await paseo.projects.list()).projects));
  server.handle(readOverview, ({ directory }) => overviewOf(directory));
  server.handle(readHistory, ({ directory, ticket }) => historyOf(directory, ticket));
  server.handle(readRun, ({ directory, run }) => runOf(directory, run));
  server.handle(locateTicket, ({ directory, ticket }) => fileOf(directory, ticket));
}
