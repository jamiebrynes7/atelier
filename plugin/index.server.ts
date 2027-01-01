import type { PluginServerContext } from "@getpaseo/plugin/server";
import { serveCaptures } from "./server/capture/index.ts";
import { noteTurns } from "./server/notes/turns.ts";
import { serveStudios } from "./server/studios/index.ts";
import { giveWorkersTools } from "./server/tools/index.ts";
import { clearUnlessNeeded } from "./server/unread.ts";

export default function contribute(server: PluginServerContext) {
  serveStudios(server);
  const stopNotingTurns = noteTurns(server, clearUnlessNeeded);
  const stopGivingTools = giveWorkersTools(server);
  const stopCapturing = serveCaptures(server);
  return async () => {
    await stopCapturing();
    stopNotingTurns();
    stopGivingTools();
  };
}
