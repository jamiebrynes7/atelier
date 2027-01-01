import { z } from "zod";
import { isUnfinished, type Overview } from "../../shared/studios.ts";
import { type Job, type JobOutcome, stopped } from "../../shared/threads.ts";
import { messageOf } from "../errors.ts";
import { call, callToItsEnd, CliFailure, type Ended } from "../studios/cli.ts";
import { overviewOf } from "../studios/overview.ts";
import { PATIENCE_MS, reconcile, type Reconciled } from "./reconciling.ts";

const DONE: JobOutcome = { status: "done" };

export async function carryOut(job: Job): Promise<JobOutcome> {
  try {
    switch (job.kind) {
      case "hand over":
        return await handOver(job);
      case "stop":
        return await stop(job);
      case "start thread":
        return await startThread(job);
    }
  } catch (cause) {
    if (cause instanceof CliFailure && cause.mayHaveWorked) return { status: "unknown", reason: cause.message };
    return failed(messageOf(cause));
  }
}

function failed(reason: string): JobOutcome {
  return { status: "failed", reason };
}

async function handOver({ directory, thread }: { directory: string; thread: string }): Promise<JobOutcome> {
  const prints = z.object({ replaced_by: z.string() });
  await call({ studio: directory, args: ["thread", "replace", thread], prints, what: "a replacement", patienceMs: PATIENCE_MS });
  return DONE;
}

async function stop({ directory, thread }: { directory: string; thread: string }): Promise<JobOutcome> {
  const args = ["thread", "stop", thread];
  const { value, trouble } = await callToItsEnd({ studio: directory, args, prints: stopped, what: "what it stopped", patienceMs: PATIENCE_MS });
  return { status: "stopped", stopped: value, trouble };
}

async function startThread({ directory, ticket }: { directory: string; ticket: string }): Promise<JobOutcome> {
  const reconciled = await reconcile(directory);
  if (reconciled.value.corrected.some((correction) => correction?.tickets.includes(ticket))) return DONE;
  const answer = await overviewOf(directory);
  if (answer.status === "failed") return failed(answer.error);
  const run = answer.value.runs.find((run) => run.ticket.id === ticket && isUnfinished(run));
  if (!run) return DONE;
  return failed(whyNotStarted(reconciled, run));
}

function whyNotStarted({ value, trouble }: Ended<Reconciled>, { ticket: { id: ticket }, thread, worker }: Overview["runs"][number]): string {
  if (thread === null) return `No thread holds ${ticket}, so a thread has to claim it`;
  if (value.being_replaced.includes(thread)) return "Another command is replacing or stopping the old thread";
  const reasons = [
    value.not_replaced.find((failure) => failure.thread === thread),
    value.failed.find((failure) => failure.ticket === ticket),
    value.unchecked.find(({ tickets }) => tickets.includes(ticket)),
  ];
  const reason = reasons.find((failure) => failure !== undefined)?.reason ?? trouble;
  if (reason !== null) return reason;
  return worker === null ? `The start of the worker on ${ticket} has not finished` : `Paseo still has the thread that holds ${ticket}`;
}
