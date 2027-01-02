import { useRpc } from "@getpaseo/plugin/client";
import { readRun } from "../../shared/history.ts";
import type { ListedAgent } from "../agents.ts";
import type { Groups, KnownStudio } from "../grouping.ts";
import { workerOf } from "../panel/subject.ts";

export function useFindWorker(agents: readonly ListedAgent[], groups: Groups<KnownStudio>): (directory: string, run: string) => Promise<string> {
  const showRun = useRpc(readRun);
  return async (directory, run) => {
    const known = workerOf(run, agents, groups);
    if (known !== null) return known;
    const answer = await showRun({ directory, run });
    if (answer.status === "failed") throw new Error(answer.error);
    if (!answer.value.worker) throw new Error("This run has no worker");
    return answer.value.worker.agent;
  };
}
