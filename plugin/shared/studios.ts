import { defineRpc } from "@getpaseo/plugin";
import { z } from "zod";

const studio = z.object({ directory: z.string(), name: z.string() });

export type Studio = z.output<typeof studio>;

const drafts = z.discriminatedUnion("status", [
  z.object({ status: z.literal("counted"), count: z.number() }),
  z.object({ status: z.literal("failed"), error: z.string() }),
]);

export type Drafts = z.output<typeof drafts>;

export const listStudios = defineRpc({
  name: "studios.list",
  input: z.object({}),
  output: z.array(studio),
});

export const countDrafts = defineRpc({
  name: "studios.drafts",
  input: studio.pick({ directory: true }),
  output: drafts,
});
