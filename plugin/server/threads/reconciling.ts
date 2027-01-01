import { z } from "zod";
import { callToItsEnd, type Ended } from "../studios/cli.ts";
import { OneAtATime } from "../studios/one-at-a-time.ts";

export const PATIENCE_MS = 15 * 60_000;

const replaced = z.object({ correction: z.literal("thread_replaced"), thread: z.string(), tickets: z.array(z.string()) });
const ofAnotherKind = z.object({ correction: z.string() }).transform(() => null);

const reconciled = z.object({
  corrected: z.array(replaced.or(ofAnotherKind)),
  unchecked: z.array(z.object({ tickets: z.array(z.string()), reason: z.string() })),
  failed: z.array(z.object({ ticket: z.string(), reason: z.string() })),
  being_replaced: z.array(z.string()),
  not_replaced: z.array(z.object({ thread: z.string(), reason: z.string() })),
});

export type Reconciled = z.output<typeof reconciled>;

const reconciles = new OneAtATime<Ended<Reconciled>>();

export function reconcile(studio: string): Promise<Ended<Reconciled>> {
  return reconciles.ask(studio, () => callToItsEnd({ studio, args: ["reconcile"], prints: reconciled, what: "what it reconciled", patienceMs: PATIENCE_MS }));
}
