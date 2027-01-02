import { defineRpc } from "@getpaseo/plugin";
import { z } from "zod";
import { answerWith } from "./answers.ts";
import { studio } from "./studios.ts";

export const finished = z.object({
  tickets: z.array(z.object({ id: z.string(), title: z.string(), status: z.enum(["done", "scrapped"]), closed_at: z.string() })),
  unreadable: z.array(z.object({ path: z.string(), reason: z.string() })),
});

export type Finished = z.output<typeof finished>;

export const readFinished = defineRpc({
  name: "threads.finished",
  input: z.object({ directory: studio.shape.directory, thread: z.string() }),
  output: answerWith(finished),
});
