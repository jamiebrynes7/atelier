import type { PluginServerContext } from "@getpaseo/plugin/server";
import { noteTurns } from "./server/notes/turns.ts";
import { serveStudios } from "./server/studios/index.ts";
import { giveWorkersTools } from "./server/tools/index.ts";

export default function contribute(server: PluginServerContext) {
  serveStudios(server);
  const stopNotingTurns = noteTurns(server);
  const stopGivingTools = giveWorkersTools(server);
  return () => {
    stopNotingTurns();
    stopGivingTools();
  };
}
