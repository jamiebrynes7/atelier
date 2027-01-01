import { randomUUID } from "node:crypto";
import type { PluginServerContext } from "@getpaseo/plugin/server";
import { captureOutcome, type Outcome, startCapture } from "../../shared/capture.ts";
import { capture } from "./capture.ts";
import { Writers } from "./writer.ts";

const FORGOTTEN: Outcome = { status: "not filed", reason: "The plugin was restarted meanwhile", mayBeFiled: true };

export function serveCaptures(server: PluginServerContext) {
  const writers = new Writers(server);
  const outcomes = new Map<string, Promise<Outcome>>();
  server.handle(startCapture, ({ text }) => {
    const id = randomUUID();
    outcomes.set(id, capture(text, server.paseo, writers));
    return { id };
  });
  server.handle(captureOutcome, async ({ id }, { push }) => push((await outcomes.get(id)) ?? FORGOTTEN));
  return () => writers.stop();
}
