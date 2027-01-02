import type { ListedAgent } from "../agents.ts";
import { type Dotted, type Groups, type KnownStudio, mostUrgent, type Run, type StudioGroups, type Thread, threadTitleOf } from "../grouping.ts";
import type { RunNeed } from "../history/events.ts";

export interface TicketRef {
  directory: string;
  id: string;
  title: string;
}

export interface Ticket extends TicketRef {
  dot: Dotted;
  need: RunNeed | null;
  signs: string;
}

export type Subject =
  | { kind: "thread"; id: string; title: string; tickets: Ticket[] | null; signs: string | null }
  | { kind: "worker"; ticket: Ticket }
  | { kind: "pending" }
  | { kind: "none" };

type Known = StudioGroups<KnownStudio>;

export function subjectOf(chat: ListedAgent | null, { studios }: Groups<KnownStudio>, isAnswered: boolean): Subject {
  if (chat === null) return { kind: isAnswered ? "none" : "pending" };
  const worked = studios.flatMap((studio) => runsIn(studio).flatMap((run) => (run.agent?.ref.id === chat.ref.id ? [ticketOf(studio, run.ticket, run.title)] : [])));
  if (worked[0]) return { kind: "worker", ticket: worked[0] };
  const held = ticketsOf(chat, studios);
  const { labels } = chat;
  const own = studios.find(({ of }) => of.studio.directory === labels.studio);
  if (held.length === 0 && own && labels.run !== undefined && labels.ticket !== undefined) {
    const title = own.of.titles.tickets[labels.ticket] ?? chat.title ?? labels.ticket;
    return { kind: "worker", ticket: ticketOf(own, labels.ticket, title) };
  }
  const title = threadTitleOf(chat, studios.map(({ of }) => of));
  if (title !== null) {
    const isKnown = studios.every(({ of }) => of.overview !== null);
    return { kind: "thread", id: chat.ref.id, title, tickets: isKnown || held.length > 0 ? held : null, signs: heldSignsOf(held, studios) };
  }
  return { kind: isAnswered && studios.every(({ of }) => of.overview !== null) ? "none" : "pending" };
}

export function workerOf(run: string, agents: readonly ListedAgent[], { studios }: Groups<KnownStudio>): string | null {
  const active = studios.flatMap(runsIn).find(({ id }) => id === run);
  return (active?.agent ?? agents.find(({ labels }) => labels.run === run))?.ref.id ?? null;
}

export function ticketIn({ studios }: Groups<KnownStudio>, { directory, id, title }: TicketRef): Ticket | null {
  const studio = studios.find(({ of }) => of.studio.directory === directory);
  return studio ? ticketOf(studio, id, title) : null;
}

function ticketsOf(chat: ListedAgent, studios: readonly Known[]): Ticket[] {
  return studios.flatMap((studio) => {
    const leases = studio.of.overview?.leases ?? [];
    return leases.filter(({ thread }) => thread === chat.ref.id).map(({ ticket }) => ticketOf(studio, ticket.id, ticket.title));
  });
}

function heldSignsOf(held: readonly Ticket[], studios: readonly Known[]): string | null {
  const known = studios.filter(({ of }) => of.overview !== null).map(({ of }) => of.studio.directory);
  if (known.length === 0) return null;
  return JSON.stringify(known.map((studio) => [studio, held.filter(({ directory }) => directory === studio).map(({ id }) => id).sort()]));
}

function ticketOf(studio: Known, id: string, title: string): Ticket {
  const runs = runsIn(studio).filter(({ ticket }) => ticket === id);
  const dot = mostUrgent(runs);
  return { directory: studio.of.studio.directory, id, title, dot, need: needOf(runs, dot), signs: signsOf(studio, id, runs) };
}

function needOf(runs: readonly Run[], dot: Dotted): RunNeed | null {
  const urgent = runs.find(({ need, state }) => need !== null && state === dot);
  return urgent?.need && (urgent.state === "failed" || urgent.state === "needs you") ? { ...urgent.need, run: urgent.id, state: urgent.state } : null;
}

function signsOf({ of: { overview } }: Known, ticket: string, runs: readonly Run[]): string {
  const stages = overview?.runs.filter((run) => run.ticket.id === ticket).map(({ id, stage }) => [id, stage]) ?? [];
  const workers = runs.map(({ agent }) => agent && [agent.ref.id, agent.status, agent.attentionReason, agent.question, agent.notes]);
  return JSON.stringify([stages, workers]);
}

function runsIn(studio: Known): Run[] {
  return [...threadsIn(studio).flatMap(({ runs }) => runs), ...sectionsOf(studio).flatMap(({ runs }) => runs)];
}

function threadsIn(studio: Known): Thread[] {
  return sectionsOf(studio).flatMap(({ threads }) => threads);
}

function sectionsOf({ workstreams, inbox }: Known) {
  return [...workstreams, inbox];
}
