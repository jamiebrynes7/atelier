import { defineRpc, defineSubscription } from "@getpaseo/plugin";
import { z } from "zod";

const stoppedRun = z.object({
  run: z.string(),
  title: z.string(),
  also_ended: z.array(z.string()),
  open_pull_request: z.string().nullable(),
  unchecked_pull_request: z.object({ url: z.string(), error: z.string() }).optional(),
  unsaved_report: z.string().nullable(),
  left_behind: z.array(z.string()),
});

export const stopped = z.object({
  stopped: z.array(stoppedRun),
  kept: z.array(z.object({ run: z.string(), workspace: z.string(), reason: z.string() })),
  cleaning_error: z.string().optional(),
  not_stopped: z.array(z.object({ ticket: z.string(), title: z.string(), run: z.string().nullable(), reason: z.string() })),
});

export type Stopped = z.output<typeof stopped>;

const ofThread = z.object({ directory: z.string(), thread: z.string() });

export const job = z.discriminatedUnion("kind", [
  ofThread.extend({ kind: z.literal("hand over") }),
  ofThread.extend({ kind: z.literal("stop") }),
  z.object({ kind: z.literal("start thread"), directory: z.string(), ticket: z.string() }),
]);

export type Job = z.output<typeof job>;

export const jobOutcome = z.discriminatedUnion("status", [
  z.object({ status: z.literal("done") }),
  z.object({ status: z.literal("stopped"), stopped, trouble: z.string().nullable() }),
  z.object({ status: z.literal("failed"), reason: z.string() }),
  z.object({ status: z.literal("unknown"), reason: z.string() }),
]);

export type JobOutcome = z.output<typeof jobOutcome>;

export const startJob = defineRpc({
  name: "threads.start_job",
  input: job,
  output: z.object({ id: z.string() }),
});

export const outcomeOfJob = defineSubscription({
  name: "threads.job_outcome",
  input: z.object({ id: z.string() }),
  event: jobOutcome,
});
