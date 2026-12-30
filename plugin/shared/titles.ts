import { defineSettings } from "@getpaseo/plugin";
import { z } from "zod";
import type { Overview } from "./studios.ts";

export const TICKETS_REMEMBERED = 500;

const byId = z.record(z.string(), z.string());
const titles = z.object({ workstreams: byId, tickets: byId });
const saved = z.object({ studios: z.record(z.string(), titles).default({}) });

export type Titles = z.output<typeof titles>;
export type SavedTitles = z.output<typeof saved>;

export const NO_TITLES: Titles = { workstreams: {}, tickets: {} };

export const lastTitles = defineSettings({ id: "titles", scope: "device", version: 1, schema: saved });

export function remembering(before: SavedTitles, read: readonly { directory: string; overview: Overview }[]): SavedTitles | null {
  const changed = read.flatMap(({ directory, overview }) => {
    const known = before.studios[directory] ?? NO_TITLES;
    const seen = titlesIn(overview);
    if (includes(known.workstreams, seen.workstreams) && includes(known.tickets, seen.tickets)) return [];
    const workstreams = { ...known.workstreams, ...seen.workstreams };
    return [[directory, { workstreams, tickets: newest(known.tickets, seen.tickets) }]];
  });
  return changed.length > 0 ? { studios: { ...before.studios, ...Object.fromEntries(changed) } } : null;
}

function titlesIn({ workstreams, leases, runs }: Overview): Titles {
  const titled = (items: { id: string; title: string }[]) => Object.fromEntries(items.map(({ id, title }) => [id, title]));
  return { workstreams: titled(workstreams), tickets: titled([...leases, ...runs].map(({ ticket }) => ticket)) };
}

function includes(known: Record<string, string>, seen: Record<string, string>): boolean {
  return Object.entries(seen).every(([id, title]) => known[id] === title);
}

function newest(known: Record<string, string>, seen: Record<string, string>): Record<string, string> {
  const older = Object.entries(known).filter(([id]) => !(id in seen));
  const room = Math.max(0, TICKETS_REMEMBERED - Object.keys(seen).length);
  return Object.fromEntries([...older.slice(Math.max(0, older.length - room)), ...Object.entries(seen)]);
}
