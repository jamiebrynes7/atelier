import type { PluginAgentSnapshot } from "@getpaseo/plugin";
import type { Notes, Status } from "./notes.ts";
import type { Stage } from "./studios.ts";

export const STOPPED_AFTER_MS = 30_000;
const STOPPED = "Stopped without a request";

export interface Need {
  text: string;
  since: string;
}

export interface KnownNeed extends Need {
  cause: "question" | "request" | "status" | "failed" | "stopped";
}

export type Observed = Pick<PluginAgentSnapshot, "status" | "attentionReason" | "requiresAttention" | "backgroundWork"> & {
  question: Need | null;
};

export type Judged = Observed & { createdAt: string; notes: Notes };

type Settled = "waiting" | "accepted" | "idle";

export type Standing = { state: "failed" | "needs you"; need: KnownNeed } | { state: "running" | Settled; need: null };

interface Work {
  title: string;
  request: Need | null;
  needsUser: string | undefined;
  settled: Settled | null;
}

export function isFinished(agent: Judged, holdsLease: boolean): boolean {
  return lastStatusOf(agent)?.kind === "archivable" && !holdsLease;
}

export function threadStanding(agent: Judged, thread: { title: string; holdsLease: boolean; hasRuns: boolean }, now: number): Standing {
  const status = lastStatusOf(agent);
  const isWaiting = thread.hasRuns || hasWorkInFlight(agent);
  const settled = isFinished(agent, thread.holdsLease) ? "idle" : isWaiting ? "waiting" : null;
  return standingOf(agent, { title: thread.title, request: null, needsUser: status?.kind === "needs_user" ? status.text : undefined, settled }, now);
}

export function runStanding(agent: Judged, run: { title: string; stage: Stage | null }, now: number): Standing {
  const { request, report } = agent.notes;
  const isWaiting = run.stage === "reported" || report !== null || hasWorkInFlight(agent);
  const settled = run.stage === "accepted" ? "accepted" : isWaiting ? "waiting" : null;
  const open = request && { text: request.ask, since: request.requested_at };
  return standingOf(agent, { title: run.title, request: open, needsUser: undefined, settled }, now);
}

function standingOf(agent: Judged, { title, request, needsUser, settled }: Work, now: number): Standing {
  const endedAt = lastTurnEndOf(agent);
  const since = endedAt ?? agent.createdAt;
  const open = openOf(agent, request);
  if (hasFailed(agent)) return { state: "failed", need: open ?? { text: `${title} failed`, since, cause: "failed" } };
  if (open) return { state: "needs you", need: open };
  if (agent.status === "running") return { state: "running", need: null };
  if (needsUser !== undefined) return { state: "needs you", need: { text: needsUser, since, cause: "status" } };
  if (settled) return { state: settled, need: null };
  const hasStopped = isIdle(agent) && endedAt !== null && now - Date.parse(endedAt) >= STOPPED_AFTER_MS;
  return hasStopped ? { state: "needs you", need: { text: STOPPED, since, cause: "stopped" } } : { state: "idle", need: null };
}

function openOf({ question }: Judged, request: Need | null): KnownNeed | null {
  if (question) return { ...question, cause: "question" };
  return request && { ...request, cause: "request" };
}

function hasFailed({ status, requiresAttention, attentionReason }: Judged): boolean {
  return status === "error" || (status !== "running" && requiresAttention && attentionReason === "error");
}

export function isIdle({ status }: Pick<Judged, "status">): boolean {
  return status === "idle" || status === "closed";
}

function hasWorkInFlight(agent: Judged): boolean {
  const { status, backgroundWork, notes: { turn } } = agent;
  const hasSubagent = status !== "closed" && turn?.phase === "ended" && turn.has_running_subagent;
  return backgroundWork.count > 0 || hasSubagent || lastStatusOf(agent)?.kind === "waiting_on";
}

function lastStatusOf({ notes: { turn } }: Judged): Status | null {
  return turn?.phase === "ended" ? turn.status : null;
}

function lastTurnEndOf({ status, notes: { turn } }: Judged): string | null {
  if (turn?.phase === "ended") return turn.ended_at;
  const wasCutOff = turn !== null && status === "closed";
  return wasCutOff ? turn.started_at : null;
}
