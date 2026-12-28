import { z } from "zod";

export const WORKER_LABEL = "atelier-worker";

const workerSchema = z.object({
  kind: z.enum(["change", "probe"]),
  criteria: z.array(z.string()),
});

export type Worker = z.output<typeof workerSchema>;

export function workerFrom(labels: Readonly<Record<string, string>>): Worker | undefined {
  const label = labels[WORKER_LABEL];
  if (label === undefined) return undefined;
  try {
    return workerSchema.parse(JSON.parse(label));
  } catch (cause) {
    throw new Error(`the label ${WORKER_LABEL} doesn't describe a worker: ${label}`, { cause });
  }
}
