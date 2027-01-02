import type { Backlog, ListedTicket } from "../../shared/backlog.ts";
import { INBOX } from "../needs.ts";
import { STATES, stateOf, type TicketState } from "./standing.ts";

export interface BacklogTicket extends ListedTicket {
  state: TicketState;
}

export interface Group {
  workstream: string | null;
  title: string;
  hasText: boolean;
  tickets: BacklogTicket[];
}

export interface Narrowed {
  search: string;
  repository: string | null;
}

const PRIORITIES = ["high", "normal", "low"] as const satisfies readonly ListedTicket["priority"][];

export function groupsIn({ tickets, workstreams, overview }: Backlog): Group[] {
  const sorted = tickets.map((ticket) => ({ ...ticket, state: stateOf(ticket, overview) })).sort(inOrder);
  const ticketsOf = (id: string | null) => sorted.filter(({ workstream }) => workstream === id);
  const open = [...workstreams].sort(oldestFirst).map(({ id, title }) => ({ workstream: id, title, hasText: true, tickets: ticketsOf(id) }));
  const missing = new Set(tickets.flatMap(({ workstream }) => workstream ?? []).filter((id) => !workstreams.some((known) => known.id === id)));
  const titleOf = (id: string) => overview.workstreams.find((known) => known.id === id)?.title ?? id;
  const unread = [...missing].sort().map((id) => ({ workstream: id, title: titleOf(id), hasText: false, tickets: ticketsOf(id) }));
  return [...open, ...unread, { workstream: null, title: INBOX, hasText: false, tickets: ticketsOf(null) }];
}

export function narrowed(groups: readonly Group[], { search, repository }: Narrowed): Group[] {
  const text = search.trim().toLowerCase();
  if (text === "" && repository === null) return [...groups];
  const isShown = ({ id, title, repositories }: BacklogTicket) =>
    (repository === null || repositories.includes(repository)) && (id.toLowerCase().includes(text) || title.toLowerCase().includes(text));
  return groups.map((group) => ({ ...group, tickets: group.tickets.filter(isShown) })).filter(({ tickets, workstream }) => tickets.length > 0 || (text === "" && workstream === null));
}

export function repositoriesIn(backlogs: readonly (Backlog | null)[]): string[] {
  const named = backlogs.flatMap((backlog) => backlog?.tickets.flatMap(({ repositories }) => repositories) ?? []);
  return [...new Set(named)].sort((a, b) => a.localeCompare(b));
}

function inOrder(a: BacklogTicket, b: BacklogTicket): number {
  return STATES.indexOf(a.state) - STATES.indexOf(b.state) || PRIORITIES.indexOf(a.priority) - PRIORITIES.indexOf(b.priority) || oldestFirst(a, b);
}

function oldestFirst(a: { id: string; created_at: string }, b: { id: string; created_at: string }): number {
  return Date.parse(a.created_at) - Date.parse(b.created_at) || a.id.localeCompare(b.id);
}
