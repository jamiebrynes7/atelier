import type { Answer } from "../../shared/answers.ts";
import { type Finished, finished } from "../../shared/finished.ts";
import { ask } from "./cli.ts";

export function finishedBy(studio: string, thread: string): Promise<Answer<Finished>> {
  return ask({ studio, args: ["thread", "finished", thread], prints: finished, what: "the finished tickets" });
}
