import type { Ticket } from "./subject.ts";

export function ordered(tickets: readonly Ticket[], shownBefore: readonly string[] | null): Ticket[] {
  if (shownBefore === null) return byRank(tickets, ({ dot }) => (dot === "failed" ? 0 : dot === "needs you" ? 1 : 2));
  const position = new Map(shownBefore.map((id, index) => [id, index]));
  return byRank(tickets, ({ id }) => position.get(id) ?? shownBefore.length);
}

function byRank(tickets: readonly Ticket[], rank: (ticket: Ticket) => number): Ticket[] {
  return [...tickets].sort((a, b) => rank(a) - rank(b));
}
