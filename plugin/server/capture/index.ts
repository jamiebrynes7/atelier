import type { PluginServerContext } from "@getpaseo/plugin/server";
import { captureOutcome, type Outcome, startCapture } from "../../shared/capture.ts";
import { LongWork } from "../long-work.ts";
import { capture } from "./capture.ts";
import { Writers } from "./writer.ts";

export function serveCaptures(server: PluginServerContext) {
  const writers = new Writers(server);
  const captures = new LongWork<Outcome>({ status: "not filed", reason: "The plugin was restarted meanwhile", mayBeFiled: true });
  server.handle(startCapture, ({ text }) => captures.start(capture(text, server.paseo, writers)));
  server.handle(captureOutcome, async (started, { push }) => push(await captures.outcomeOf(started)));
  return () => writers.stop();
}
