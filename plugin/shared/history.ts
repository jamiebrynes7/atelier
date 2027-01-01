import { defineRpc } from "@getpaseo/plugin";
import { z } from "zod";
import { answerWith } from "./answers.ts";
import { studio } from "./studios.ts";

export const CAUSES = ["ci", "conflict", "gap", "user", "gone"] as const;
export const OUTCOMES = ["landed", "answered", "rejected", "failed", "abandoned"] as const;

const UNKNOWN = "unknown";
const time = z.string();
const ofRun = { time, run: z.string() };
const requested = { ...ofRun, ask: z.string(), link: z.string().optional() };
const proposed = { ...ofRun, pr: z.string() };
const checked = { ...ofRun, link: z.string() };

export const event = z.discriminatedUnion("kind", [
  z.object({ kind: z.literal("created"), time }),
  z.object({ kind: z.literal("imported"), time }),
  z.object({ kind: z.literal("status_changed"), time, to: z.string() }),
  z.object({ kind: z.literal("leased"), time, thread: z.string() }),
  z.object({ kind: z.literal("released"), time }),
  z.object({ kind: z.literal("handed_over"), time, from: z.string(), to: z.string() }),
  z.object({
    kind: z.literal("run_started"),
    ...ofRun,
    run_kind: z.enum(["change", "probe", UNKNOWN]).catch(UNKNOWN),
    repository: z.string(),
    continues: z.string().optional(),
    because: z.enum([...CAUSES, UNKNOWN]).optional().catch(UNKNOWN),
  }),
  z.object({ kind: z.literal("reported"), ...ofRun, met: z.number(), total: z.number() }),
  z.object({ kind: z.literal("answered"), ...ofRun }),
  z.object({ kind: z.literal("run_ended"), ...ofRun, outcome: z.enum([...OUTCOMES, UNKNOWN]).catch(UNKNOWN) }),
  z.object({ kind: z.literal("request_opened"), ...requested }),
  z.object({ kind: z.literal("request_closed"), ...requested }),
  z.object({ kind: z.literal("worker_failed"), ...ofRun }),
  z.object({ kind: z.literal("worker_stopped"), ...ofRun }),
  z.object({ kind: z.literal("pr_opened"), ...proposed }),
  z.object({ kind: z.literal("pr_merged"), ...proposed }),
  z.object({ kind: z.literal("pr_closed"), ...proposed }),
  z.object({ kind: z.literal("ci_passed"), ...checked }),
  z.object({ kind: z.literal("ci_failed"), ...checked }),
  z.object({ kind: z.literal("unknown"), time, name: z.string() }),
]);

export type Event = z.output<typeof event>;
export type EventOf<Kind extends Event["kind"]> = Extract<Event, { kind: Kind }>;

const history = z.object({ events: z.array(event), unreadable: z.number(), isComplete: z.boolean() });

export type History = z.output<typeof history>;

const verdict = z.discriminatedUnion("met", [
  z.object({ id: z.string(), met: z.literal(true), evidence: z.string() }),
  z.object({ id: z.string(), met: z.literal(false), reason: z.string() }),
]);

const change = z.object({
  criteria: z.array(verdict),
  follow_ups: z.array(z.object({ title: z.string(), why_not_now: z.string() })),
});

const probe = z.object({ answer: z.string(), evidence: z.string(), recommendation: z.string() });

export const run = z.object({
  worker: z.object({ agent: z.string() }).optional(),
  criteria: z.array(z.object({ id: z.string(), text: z.string() })),
  report: z.union([change, probe]).nullable(),
});

export type ShownRun = z.output<typeof run>;

const { directory } = studio.shape;

export const readHistory = defineRpc({
  name: "tickets.history",
  input: z.object({ directory, ticket: z.string() }),
  output: answerWith(history),
});

export const readRun = defineRpc({
  name: "runs.show",
  input: z.object({ directory, run: z.string() }),
  output: answerWith(run),
});

export const locateTicket = defineRpc({
  name: "tickets.locate",
  input: z.object({ directory, ticket: z.string() }),
  output: answerWith(z.string()),
});
