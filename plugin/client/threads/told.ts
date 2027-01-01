import type { JobOutcome, Stopped } from "../../shared/threads.ts";

export interface Remark {
  text: string;
  link: string | null;
}

export interface Told {
  thread: "archived" | "not archived" | "unknown";
  remarks: Remark[];
}

type StoppedRun = Stopped["stopped"][number];

const remark = (text: string, link: string | null = null): Remark => ({ text, link });

export function toldBy(outcome: JobOutcome): Told | null {
  if (outcome.status === "failed") return { thread: "not archived", remarks: [remark(plain(outcome.reason))] };
  if (outcome.status === "unknown") return { thread: "unknown", remarks: [remark(`${plain(outcome.reason)}. It is not known whether all the work was stopped. Trying again carries on with what is left.`)] };
  if (outcome.status === "done") return null;
  const { stopped, trouble } = outcome;
  const notStopped = stopped.not_stopped.map(({ title, reason }) => remark(`“${title}” could not be stopped: ${reason}`));
  const isUnexplained = trouble !== null && notStopped.length === 0;
  const remarks = [
    ...notStopped,
    ...(isUnexplained ? [remark(plain(trouble))] : []),
    ...stopped.kept.map(({ run, reason }) => remark(`The worker on “${titleOf(run, stopped)}” and its workspace were kept: ${reason}`)),
    ...(stopped.cleaning_error === undefined ? [] : [remark(`Not every workspace could be archived: ${stopped.cleaning_error}`)]),
    ...stopped.stopped.flatMap(remarksOn),
  ];
  if (trouble === null && remarks.length === 0) return null;
  return { thread: trouble === null ? "archived" : "not archived", remarks };
}

export function plain(reason: string): string {
  return reason.replaceAll(/^atelier: /gm, "");
}

function remarksOn({ title, open_pull_request, unchecked_pull_request, unsaved_report, left_behind }: StoppedRun): Remark[] {
  return [
    ...(open_pull_request === null ? [] : [remark(`The pull request for “${title}” stays open`, open_pull_request)]),
    ...(unchecked_pull_request ? [remark(`The pull request for “${title}” may still be open`, unchecked_pull_request.url)] : []),
    ...(unsaved_report === null ? [] : [remark(`The last report on “${title}” could not be saved: ${unsaved_report}`)]),
    ...left_behind.map((leftover) => remark(`The start of “${title}” left behind ${leftover}`)),
  ];
}

function titleOf(run: string, { stopped }: Stopped): string {
  return stopped.find((known) => known.run === run || known.also_ended.includes(run))?.title ?? run;
}
