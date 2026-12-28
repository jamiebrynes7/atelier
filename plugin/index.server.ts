import type { PluginServerContext } from "@getpaseo/plugin/server";
import { giveWorkersTools } from "./server/tools/index.ts";

export default function contribute(server: PluginServerContext) {
  return giveWorkersTools(server);
}
