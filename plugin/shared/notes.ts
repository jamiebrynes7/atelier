import { z } from "zod";

const status = z.discriminatedUnion("kind", [
  z.object({ kind: z.literal("needs_user"), text: z.string() }),
  z.object({ kind: z.literal("waiting_on"), text: z.string() }),
  z.object({ kind: z.literal("archivable") }),
]);

export type Status = z.output<typeof status>;

const request = z.object({ ask: z.string(), requested_at: z.iso.datetime() });
const report = z.object({ reported_at: z.iso.datetime() });
const turn = z.discriminatedUnion("phase", [
  z.object({ phase: z.literal("started"), started_at: z.iso.datetime() }),
  z.object({ phase: z.literal("ended"), ended_at: z.iso.datetime(), has_running_subagent: z.boolean(), status: status.nullable().catch(null) }),
]);

const NOTES = {
  request: { key: "atelier.request", schema: request },
  report: { key: "atelier.report", schema: report },
  turn: { key: "atelier.turn", schema: turn },
} as const;

type Name = keyof typeof NOTES;

export type Notes = { [Key in Name]: z.output<(typeof NOTES)[Key]["schema"]> | null };

export type EndedTurn = Extract<Notes["turn"], { phase: "ended" }>;

export const NO_NOTES: Notes = { request: null, report: null, turn: null };

export function metadataOf(changes: Partial<Notes>) {
  return Object.fromEntries(Object.entries(changes).map(([name, note]) => [NOTES[name as Name].key, note]));
}

export function notesIn(metadata: Readonly<Record<string, unknown>>): Notes {
  const read = <Key extends Name>(name: Key) => (NOTES[name].schema.safeParse(metadata[NOTES[name].key]).data ?? null) as Notes[Key];
  return { request: read("request"), report: read("report"), turn: read("turn") };
}
