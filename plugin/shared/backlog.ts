import { defineRpc, defineSettings } from "@getpaseo/plugin";
import { z } from "zod";
import { answerWith } from "./answers.ts";
import { overview, studio } from "./studios.ts";

const fields = {
  id: z.string(),
  title: z.string(),
  kind: z.string().nullable(),
  status: z.enum(["draft", "ready", "accepted", "done", "scrapped"]),
  priority: z.enum(["high", "normal", "low"]),
  created_at: z.string(),
  repositories: z.array(z.string()),
  workstream: z.string().nullable(),
  lease: z.object({ thread: z.string(), state: z.enum(["held", "dropped", "unknown"]) }).nullable(),
  open_blockers: z.array(z.string()),
};

export const listedTicket = z.object(fields);

export const ticketText = z.object({
  ...fields,
  blockers: z.array(z.string()),
  criteria: z.object({ items: z.array(z.object({ id: z.string(), text: z.string() })) }),
  body: z.string(),
});

export const listedWorkstream = z.object({ id: z.string(), title: z.string(), created_at: z.string() });

export const workstreamText = listedWorkstream.extend({ body: z.string() });

export const listedKind = z.object({ name: z.string(), icon: z.string(), color: z.string() });

export const unreadableFile = z.object({ path: z.string(), reason: z.string() });

export const backlog = z.object({
  tickets: z.array(listedTicket),
  workstreams: z.array(listedWorkstream),
  kinds: z.array(listedKind),
  overview,
  unreadable: z.array(unreadableFile),
});

export type Backlog = z.output<typeof backlog>;
export type ListedTicket = z.output<typeof listedTicket>;
export type ListedKind = z.output<typeof listedKind>;
export type TicketText = z.output<typeof ticketText>;
export type WorkstreamText = z.output<typeof workstreamText>;

const { directory } = studio.shape;

export const readBacklog = defineRpc({ name: "backlog.read", input: z.object({ directory }), output: answerWith(backlog) });

export const readTicket = defineRpc({
  name: "backlog.ticket",
  input: z.object({ directory, ticket: z.string() }),
  output: answerWith(ticketText),
});

export const readWorkstream = defineRpc({
  name: "backlog.workstream",
  input: z.object({ directory, workstream: z.string() }),
  output: answerWith(workstreamText),
});

export const backlogView = defineSettings({
  id: "backlog",
  scope: "device",
  version: 1,
  schema: z.object({ unfolded: z.array(z.string()).default([]), repository: z.string().nullable().default(null) }),
});

export type BacklogView = z.output<typeof backlogView.schema>;
