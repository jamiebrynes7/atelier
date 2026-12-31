import { z } from "zod";

export function answerWith<Schema extends z.ZodType>(value: Schema) {
  return z.discriminatedUnion("status", [
    z.object({ status: z.literal("read"), value }),
    z.object({ status: z.literal("failed"), error: z.string() }),
  ]);
}

export type Answer<Value> = { status: "read"; value: Value } | { status: "failed"; error: string };
