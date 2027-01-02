import type { PluginServerContext } from "@getpaseo/plugin/server";
import { readBacklog, readTicket, readWorkstream } from "../../shared/backlog.ts";
import { locateTicket, readHistory, readRun } from "../../shared/history.ts";
import { readFinished } from "../../shared/finished.ts";
import { listStudios, readOverview } from "../../shared/studios.ts";
import { backlogOf, ticketOf, workstreamOf } from "./backlog.ts";
import { studiosAmong } from "./find.ts";
import { finishedBy } from "./finished.ts";
import { fileOf, historyOf, runOf } from "./history.ts";
import { overviewOf } from "./overview.ts";

export function serveStudios(server: PluginServerContext) {
  server.handle(listStudios, async (_input, { paseo }) => studiosAmong((await paseo.projects.list()).projects));
  server.handle(readOverview, ({ directory }) => overviewOf(directory));
  server.handle(readBacklog, ({ directory }) => backlogOf(directory));
  server.handle(readTicket, ({ directory, ticket }) => ticketOf(directory, ticket));
  server.handle(readWorkstream, ({ directory, workstream }) => workstreamOf(directory, workstream));
  server.handle(readFinished, ({ directory, thread }) => finishedBy(directory, thread));
  server.handle(readHistory, ({ directory, ticket }) => historyOf(directory, ticket));
  server.handle(readRun, ({ directory, run }) => runOf(directory, run));
  server.handle(locateTicket, ({ directory, ticket }) => fileOf(directory, ticket));
}
