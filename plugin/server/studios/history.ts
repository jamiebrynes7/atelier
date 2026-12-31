import path from "node:path";
import { z } from "zod";
import type { Answer } from "../../shared/answers.ts";
import { type Event, event, type History, run, type ShownRun } from "../../shared/history.ts";
import { ask } from "./cli.ts";
import { OneAtATime } from "./one-at-a-time.ts";

const ofAnotherKind = z.object({ kind: z.string(), time: z.string() }).transform(({ kind, time }): Event => ({ kind: "unknown", time, name: kind }));

const printedHistory = z
  .object({ events: z.array(event.or(ofAnotherKind)), unreadable: z.array(z.unknown()), unreachable: z.array(z.unknown()) })
  .transform(({ events, unreadable, unreachable }): History => ({ events, unreadable: unreadable.length, isComplete: unreachable.length === 0 }));

const printedTicket = z.object({ path: z.string() });

const histories = new OneAtATime<Answer<History>>();

export function historyOf(studio: string, ticket: string): Promise<Answer<History>> {
  const read = () => ask({ studio, args: ["ticket", "history", ticket], prints: printedHistory, what: "a history" });
  return histories.ask(JSON.stringify([studio, ticket]), read);
}

export function runOf(studio: string, id: string): Promise<Answer<ShownRun>> {
  return ask({ studio, args: ["run", "show", id], prints: run, what: "a run" });
}

export function fileOf(studio: string, ticket: string): Promise<Answer<string>> {
  const prints = printedTicket.transform((shown) => path.join(studio, shown.path));
  return ask({ studio, args: ["ticket", "show", ticket], prints, what: "a ticket" });
}
