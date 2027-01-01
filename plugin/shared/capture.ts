import { defineRpc, defineSubscription } from "@getpaseo/plugin";
import { z } from "zod";

export const COMMAND = "capture";

const filed = z.object({ id: z.string(), title: z.string(), kind: z.string(), body: z.string() });

export const outcome = z.discriminatedUnion("status", [
  z.object({ status: z.literal("written up"), ticket: filed }),
  z.object({ status: z.literal("as typed"), ticket: filed, reason: z.string() }),
  z.object({ status: z.literal("not filed"), reason: z.string(), mayBeFiled: z.boolean() }),
]);

export type FiledTicket = z.output<typeof filed>;
export type Outcome = z.output<typeof outcome>;

export const startCapture = defineRpc({
  name: "capture.start",
  input: z.object({ text: z.string().regex(/\S/) }),
  output: z.object({ id: z.string() }),
});

export const captureOutcome = defineSubscription({
  name: "capture.outcome",
  input: z.object({ id: z.string() }),
  event: outcome,
});
