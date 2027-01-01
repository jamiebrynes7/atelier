import type { PluginRpcContract, PluginSubscriptionContract } from "@getpaseo/plugin";
import type { PluginClientContext } from "@getpaseo/plugin/client";
import type { z } from "zod";

type Started = z.ZodObject<{ id: z.ZodString }>;

interface LongWork<Input extends z.ZodType, Outcome extends z.ZodType> {
  start: PluginRpcContract<Input, Started>;
  outcome: PluginSubscriptionContract<Started, Outcome>;
}

export class LostContact extends Error {}

export async function finished<Input extends z.ZodType, Outcome extends z.ZodType>(
  client: Pick<PluginClientContext, "rpc" | "subscribe">,
  { start, outcome }: LongWork<Input, Outcome>,
  input: Parameters<typeof client.rpc<Input, Started>>[1],
): Promise<z.output<Outcome>> {
  const started = await client.rpc(start, input);
  let subscription: ReturnType<typeof client.subscribe> | undefined;
  try {
    return await new Promise((resolve, reject) => {
      const lose = (error?: Error) => reject(new LostContact(error?.message ?? "The plugin gave no answer"));
      subscription = client.subscribe(outcome, started, resolve, { onClosed: ({ error }) => lose(error) });
      subscription.ready.catch(lose);
    });
  } finally {
    subscription?.();
  }
}
