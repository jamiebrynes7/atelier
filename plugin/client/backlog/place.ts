import type { PluginScreenParams } from "@getpaseo/plugin/client";

export const SCREEN = "backlog";

export type Opened = { directory: string } & ({ kind: "ticket" | "workstream"; id: string });

export function paramsFor({ directory, kind, id }: Opened): PluginScreenParams {
  return { studio: directory, [kind]: id };
}

export function openedIn({ studio, ticket, workstream }: PluginScreenParams): Opened | null {
  if (studio === undefined) return null;
  if (ticket !== undefined) return { directory: studio, kind: "ticket", id: ticket };
  return workstream === undefined ? null : { directory: studio, kind: "workstream", id: workstream };
}

export function isSame(a: Opened | null, b: Opened): boolean {
  return a !== null && a.directory === b.directory && a.kind === b.kind && a.id === b.id;
}

export function groupKey(directory: string, workstream: string | null): string {
  return JSON.stringify([directory, workstream]);
}
