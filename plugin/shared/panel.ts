import { defineSettings } from "@getpaseo/plugin";
import { z } from "zod";

export const REMEMBERED = 500;

const newest = <Item>(items: readonly Item[]) => items.slice(-REMEMBERED);

const added = z.object({ workspaces: z.array(z.string()).default([]) });
const opened = z.object({ tickets: z.array(z.object({ thread: z.string(), ticket: z.string() })).default([]) });

export type OpenTickets = z.output<typeof opened>["tickets"];

export const panelAdded = defineSettings({ id: "panel-added", scope: "device", version: 1, schema: added });
export const openTickets = defineSettings({ id: "open-tickets", scope: "device", version: 1, schema: opened });

export function withWorkspace(workspaces: readonly string[], workspace: string): string[] {
  return newest([...workspaces.filter((other) => other !== workspace), workspace]);
}

export function openIn(tickets: OpenTickets, thread: string): string | null {
  return tickets.find((open) => open.thread === thread)?.ticket ?? null;
}

export function afterClick(tickets: OpenTickets, thread: string, ticket: string): OpenTickets {
  const others = tickets.filter((open) => open.thread !== thread);
  return openIn(tickets, thread) === ticket ? others : newest([...others, { thread, ticket }]);
}
