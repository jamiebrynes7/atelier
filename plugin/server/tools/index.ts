import type { AgentToolDefinition, PluginServerContext } from "@getpaseo/plugin/server";
import { report } from "./report.ts";
import { request, requestDone } from "./request.ts";
import { type Worker, workerFrom } from "./worker.ts";

export function giveWorkersTools(server: PluginServerContext) {
  return server.addHook("agent.open.before", async ({ request: opened }) => {
    if (opened.purpose !== "interactive") return opened;
    const worker = workerFrom(opened.labels);
    if (!worker) return opened;
    const tools = toolsFor(worker);
    const { capabilities } = opened;
    const withheld = tools.map(({ name }) => name).filter((name) => !capabilities.tools || capabilities.disabledTools.includes(name));
    if (opened.reason === "create" && withheld.length > 0) {
      throw new Error(`Paseo doesn't give agents of ${opened.provider} the tools a worker needs: ${withheld.join(", ")}`);
    }
    return { ...opened, tools: [...opened.tools, ...tools] };
  });
}

function toolsFor(worker: Worker): AgentToolDefinition[] {
  return [request, requestDone, report(worker)];
}
