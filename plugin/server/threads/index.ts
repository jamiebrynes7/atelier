import type { PluginServerContext } from "@getpaseo/plugin/server";
import { type JobOutcome, outcomeOfJob, startJob } from "../../shared/threads.ts";
import { LongWork } from "../long-work.ts";
import { lookAfterTicketsOf } from "./archived.ts";
import { carryOut } from "./jobs.ts";
import { warningsFor } from "./warnings.ts";

export function serveThreads(server: PluginServerContext) {
  const jobs = new LongWork<JobOutcome>({ status: "unknown", reason: "The plugin was restarted" });
  server.handle(startJob, (job) => jobs.start(carryOut(job)));
  server.handle(outcomeOfJob, async (started, { push }) => push(await jobs.outcomeOf(started)));
  const stopLookingAfter = server.addHook("agent.archive.after", ({ agent }, { paseo }) => lookAfterTicketsOf(agent, paseo));
  const stopWarning = server.addHook("workspace.archive.before", async ({ workspace }, { paseo }) => ({ warnings: await warningsFor(workspace.id, paseo) }));
  return () => {
    stopLookingAfter();
    stopWarning();
  };
}
