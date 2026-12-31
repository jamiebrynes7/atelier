import type { PluginClientContext } from "@getpaseo/plugin/client";
import { listStudios } from "../shared/studios.ts";

export const ASK_AGAIN_MS = 30_000;

type Withdraw = () => void | Promise<void>;

export function offerWhereStudiosAre(client: PluginClientContext, add: () => Withdraw) {
  let stopped = false;
  let next: ReturnType<typeof setTimeout> | undefined;
  let withdraw: Withdraw | undefined;

  async function hasStudio(): Promise<boolean> {
    try {
      return (await client.rpc(listStudios, {})).length > 0;
    } catch (error) {
      console.error("atelier: could not ask the host for its studios", error);
      return false;
    }
  }

  async function offer() {
    const found = await hasStudio();
    if (stopped) return;
    if (found) withdraw = add();
    else next = setTimeout(offer, ASK_AGAIN_MS);
  }

  void offer();

  return () => {
    stopped = true;
    clearTimeout(next);
    return withdraw?.();
  };
}
