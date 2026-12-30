import { defineRpc } from "@getpaseo/plugin";
import { z } from "zod";

const studio = z.object({ directory: z.string(), name: z.string() });

export type Studio = z.output<typeof studio>;

const ticket = z.object({ id: z.string(), title: z.string() });

export const overview = z.object({
  workstreams: z.array(z.object({ id: z.string(), title: z.string() })),
  leases: z.array(z.object({ thread: z.string(), ticket, workstream: z.string().nullable() })),
  runs: z.array(
    z.object({
      id: z.string(),
      ticket,
      workstream: z.string().nullable(),
      thread: z.string().nullable(),
      worker: z.string().nullable(),
      repository: z.string(),
      host: z.string(),
      stage: z.enum(["working", "reported", "accepted"]),
    }),
  ),
  inbox_drafts: z.number(),
});

export type Overview = z.output<typeof overview>;
export type Stage = Overview["runs"][number]["stage"];

const answer = z.discriminatedUnion("status", [
  z.object({ status: z.literal("read"), overview }),
  z.object({ status: z.literal("failed"), error: z.string() }),
]);

export type Answer = z.output<typeof answer>;

export const listStudios = defineRpc({
  name: "studios.list",
  input: z.object({}),
  output: z.array(studio),
});

export const readOverview = defineRpc({
  name: "studios.overview",
  input: studio.pick({ directory: true }),
  output: answer,
});
