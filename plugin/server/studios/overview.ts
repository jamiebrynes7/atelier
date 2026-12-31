import type { Answer } from "../../shared/answers.ts";
import { type Overview, overview } from "../../shared/studios.ts";
import { ask } from "./cli.ts";

export function overviewOf(studio: string): Promise<Answer<Overview>> {
  return ask({ studio, args: ["overview"], prints: overview, what: "an overview" });
}
