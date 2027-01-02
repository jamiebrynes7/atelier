import { z } from "zod";
import type { Answer } from "../../shared/answers.ts";
import { type Backlog, listedKind, listedTicket, listedWorkstream, type TicketText, ticketText, unreadableFile, type WorkstreamText, workstreamText } from "../../shared/backlog.ts";
import { ask } from "./cli.ts";
import { OneAtATime } from "./one-at-a-time.ts";
import { overviewOf } from "./overview.ts";

const unreadable = z.array(unreadableFile);
const printedTickets = z.object({ tickets: z.array(listedTicket), unreadable });
const printedWorkstreams = z.object({ workstreams: z.array(listedWorkstream), unreadable });
const printedKinds = z.object({ kinds: z.array(listedKind), unreadable });

const backlogs = new OneAtATime<Answer<Backlog>>();
const tickets = new OneAtATime<Answer<TicketText>>();
const workstreams = new OneAtATime<Answer<WorkstreamText>>();

export function backlogOf(studio: string): Promise<Answer<Backlog>> {
  return backlogs.ask(studio, () => readBacklog(studio));
}

export function ticketOf(studio: string, id: string): Promise<Answer<TicketText>> {
  const read = () => ask({ studio, args: ["ticket", "show", id], prints: ticketText, what: "a ticket" });
  return tickets.ask(JSON.stringify([studio, id]), read);
}

export function workstreamOf(studio: string, id: string): Promise<Answer<WorkstreamText>> {
  const read = () => ask({ studio, args: ["workstream", "show", id], prints: workstreamText, what: "a workstream" });
  return workstreams.ask(JSON.stringify([studio, id]), read);
}

async function readBacklog(studio: string): Promise<Answer<Backlog>> {
  const [listed, grouped, known, overview] = await Promise.all([
    ask({ studio, args: ["ticket", "list"], prints: printedTickets, what: "the tickets" }),
    ask({ studio, args: ["workstream", "list"], prints: printedWorkstreams, what: "the workstreams" }),
    ask({ studio, args: ["kind", "list"], prints: printedKinds, what: "the kinds" }),
    overviewOf(studio),
  ]);
  if (listed.status === "failed") return listed;
  if (grouped.status === "failed") return grouped;
  if (known.status === "failed") return known;
  if (overview.status === "failed") return overview;
  const byPath = new Map([...listed.value.unreadable, ...grouped.value.unreadable, ...known.value.unreadable].map((file) => [file.path, file]));
  return {
    status: "read",
    value: { tickets: listed.value.tickets, workstreams: grouped.value.workstreams, kinds: known.value.kinds, overview: overview.value, unreadable: [...byPath.values()] },
  };
}
