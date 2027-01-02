import type { Finished } from "../../shared/finished.ts";
import type { Latest } from "../latest.ts";
import type { TicketRef } from "./subject.ts";

export interface FinishedTicket extends TicketRef {
  closedAt: string;
  isScrapped: boolean;
}

export interface FinishedInStudio {
  directory: string;
  answer: Latest<Finished> | undefined;
}

export interface AllFinished {
  tickets: FinishedTicket[];
  problems: string[];
}

export function finishedIn(studios: readonly FinishedInStudio[], inFlight: readonly TicketRef[], shownError: string | null): AllFinished {
  const isInFlight = (directory: string, id: string) => inFlight.some((ticket) => ticket.directory === directory && ticket.id === id);
  const tickets = studios.flatMap(({ directory, answer }) =>
    (answer?.value?.tickets ?? [])
      .filter(({ id }) => !isInFlight(directory, id))
      .map(({ id, title, status, closed_at }) => ({ directory, id, title, closedAt: closed_at, isScrapped: status === "scrapped" })),
  );
  const errors = studios.flatMap(({ answer }) => (answer && answer.error !== null && answer.error !== shownError ? [answer.error] : []));
  const unreadable = studios.flatMap(({ answer }) => answer?.value?.unreadable.map(({ path, reason }) => `${path}: ${reason}`) ?? []);
  return {
    tickets: tickets.sort((a, b) => Date.parse(b.closedAt) - Date.parse(a.closedAt)),
    problems: [...new Set([...errors, ...unreadable])],
  };
}
