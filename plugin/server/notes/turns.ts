import type { PluginServerContext } from "@getpaseo/plugin/server";
import { z } from "zod";
import type { Status } from "../../shared/notes.ts";
import { storeNotes } from "./store.ts";

const STATUS_TOOLS = ["mcp__paseo__set_status"];

const text = z.string().regex(/\S/).optional();
const statusCall = z.object({ needs_user: text, waiting_on: text, archivable: z.boolean().optional() });

interface TimelineEntry {
  turnId?: string | null;
  item: { type: string; name?: unknown; status?: unknown; detail?: unknown };
}

export function noteTurns(server: PluginServerContext) {
  const newestTurns = new Map<string, string | null>();
  const stopNotingStarts = server.addHook("agent.turn.before", async ({ agent, turnId }, { paseo }) => {
    if (agent.background) return;
    newestTurns.set(agent.id, turnId);
    await storeNotes(paseo, agent, { turn: { phase: "started", started_at: new Date().toISOString() } });
  });
  const stopNotingEnds = server.addHook("agent.turn.after", async ({ agent, turnId }, { paseo }) => {
    if (agent.background) return;
    const ended_at = new Date().toISOString();
    const { providerSubagents, timeline } = paseo.agents.ref(agent.id);
    const unlessUnreadable = <Value>(reading: Promise<Value>, what: string) =>
      reading.catch((error: unknown) => {
        console.error(`atelier: could not read the ${what} of the agent ${agent.id}`, error);
        return null;
      });
    const [listed, turn] = await Promise.all([
      unlessUnreadable(providerSubagents.list(), "subagents"),
      unlessUnreadable(timeline.refetch({ direction: "tail", limit: 1, wholeTurns: true }), "last turn"),
    ]);
    const hasNewerTurn = newestTurns.has(agent.id) && newestTurns.get(agent.id) !== turnId;
    if (hasNewerTurn) return;
    const has_running_subagent = listed?.subagents.some((subagent) => subagent.status === "running") ?? false;
    await storeNotes(paseo, agent, {
      turn: { phase: "ended", ended_at, has_running_subagent, status: lastStatus(turn?.entries ?? [], turnId) },
    });
  });
  return () => {
    stopNotingStarts();
    stopNotingEnds();
  };
}

export function lastStatus(entries: readonly TimelineEntry[], turnId: string | null): Status | null {
  const statuses = entries.flatMap(({ turnId: of, item }) => {
    const isStatus = item.type === "tool_call" && item.status === "completed" && STATUS_TOOLS.some((name) => name === item.name);
    if (!isStatus || turnId === null || of !== turnId) return [];
    const { data } = statusCall.safeParse((item.detail as { input?: unknown } | undefined)?.input);
    const set = data && statusesSetBy(data);
    return set && set.length <= 1 ? [set[0] ?? null] : [];
  });
  return statuses.at(-1) ?? null;
}

function statusesSetBy({ needs_user, waiting_on, archivable }: z.output<typeof statusCall>): Status[] {
  return [
    ...(needs_user === undefined ? [] : [{ kind: "needs_user" as const, text: needs_user }]),
    ...(waiting_on === undefined ? [] : [{ kind: "waiting_on" as const, text: waiting_on }]),
    ...(archivable ? [{ kind: "archivable" as const }] : []),
  ];
}
