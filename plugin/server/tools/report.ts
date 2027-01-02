import { z } from "zod";
import { CHANGE_OUTCOMES, COMPLETED, PROBE_OUTCOMES, REPORT_TOOL } from "../../shared/report.ts";
import { type Fields, notingTool, type NotingTool, text } from "./checked-tool.ts";
import type { Worker } from "./worker.ts";

const COMMON = {
  name: REPORT_TOOL,
  title: "Report",
  notesWhenAccepted: (_input, reported_at) => ({ request: null, report: { reported_at } }),
} satisfies Partial<NotingTool>;

const HOW_TO_REPORT =
  "Report the result of your run to Atelier. Call it when you are done, and again if your work changes after that: the latest report counts, and each one is complete by itself. No text may be blank.";

export function report(worker: Worker) {
  return notingTool(worker.kind === "change" ? changeReport(worker.criteria) : probeReport);
}

function changeReport(criteria: string[]): NotingTool {
  return {
    ...COMMON,
    description: `${HOW_TO_REPORT} Every field is required.

- outcome: "completed", "rejected" if the user turned the design down, or "failed" if you could not deliver.
- pr: the address of the pull request. It may be null unless the outcome is "completed".
- summary: what you did.
- criteria: ${criteria.length > 0 ? `one entry for each of ${criteria.join(", ")}` : "an empty list, because this run has none"}. One that is met has "met": true and "evidence" that can be checked. One that is not has "met": false and a "reason" instead.
- decisions: the choices you made that your brief didn't settle. The list may be empty.
- follow_ups: separate work you propose, each with a "title" and "why_not_now". The list may be empty.`,
    fields: {
      outcome: z.enum(CHANGE_OUTCOMES),
      pr: z.url({ protocol: /^https?$/, error: "must be the address of the pull request, or null if there is none and the outcome is not completed" }).nullable(),
      summary: text,
      criteria: z.array(z.strictObject({ id: z.string(), met: z.boolean(), evidence: text.optional(), reason: text.optional() })),
      decisions: z.array(text),
      follow_ups: z.array(z.strictObject({ title: text, why_not_now: text })),
    },
    problemsAcrossFields: ({ outcome, pr, criteria: entries }) => [
      ...(outcome === COMPLETED && pr === null ? [`pr: must not be null when the outcome is "${COMPLETED}"`] : []),
      ...(Array.isArray(entries) ? [...entries.flatMap(unsupported), ...mismatches(entries, criteria)] : []),
    ],
  };
}

const probeReport: NotingTool = {
  ...COMMON,
  description: `${HOW_TO_REPORT} Every field is required.

- outcome: "answered", or "failed" if you could not find out.
- answer: the answer to the question. If you could not find out, say so and why.
- evidence: what you ran or read, and what it showed, so that it can be checked.
- recommendation: what should happen next.`,
  fields: {
    outcome: z.enum(PROBE_OUTCOMES),
    answer: text,
    evidence: text,
    recommendation: text,
  },
};

function unsupported(entry: unknown, index: number): string[] {
  if (!isFields(entry)) return [];
  if (typeof entry.met !== "boolean") {
    const given = ["evidence", "reason"].filter((field) => entry[field] !== undefined).length;
    return given === 1 ? [] : [`criteria[${index}]: needs either evidence, if it is met, or a reason, if it is not`];
  }
  const [needed, unwanted] = entry.met ? ["evidence", "reason"] : ["reason", "evidence"];
  const status = entry.met ? "is met" : "is not met";
  return [
    ...(entry[needed] === undefined ? [`criteria[${index}].${needed}: is missing, and the criterion ${status}`] : []),
    ...(entry[unwanted] !== undefined ? [`criteria[${index}].${unwanted}: must be left out, because the criterion ${status}`] : []),
  ];
}

function mismatches(entries: unknown[], criteria: string[]): string[] {
  const ids = entries.filter(isFields).map(({ id }) => id).filter((id) => typeof id === "string");
  const reported = new Set(ids);
  return [
    ...criteria.filter((id) => !reported.has(id)).map((id) => `criteria: ${id} is missing`),
    ...[...reported].filter((id) => !criteria.includes(id)).map((id) => `criteria: "${id}" is not a criterion of this run`),
    ...[...reported].filter((id) => ids.indexOf(id) !== ids.lastIndexOf(id)).map((id) => `criteria: "${id}" is there more than once`),
  ];
}

function isFields(value: unknown): value is Fields {
  return typeof value === "object" && value !== null;
}
