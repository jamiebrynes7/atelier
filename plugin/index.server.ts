import type { PluginServerContext } from "@getpaseo/plugin/server";
import { serveStudios } from "./server/studios/index.ts";
import { giveWorkersTools } from "./server/tools/index.ts";

export default function contribute(server: PluginServerContext) {
  serveStudios(server);
  return giveWorkersTools(server);
}
