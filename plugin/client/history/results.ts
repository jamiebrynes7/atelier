import type { ShownRun } from "../../shared/history.ts";

export interface Finding {
  key: string;
  tone: "unmet" | "met" | "follow-up";
  text: string;
  detail: string;
}

export interface ProbePassage {
  heading: string;
  text: string;
}

export interface ChangeResults {
  of: "change";
  criteria: Finding[];
  met: number;
  followUps: Finding[];
}

export type Results = ChangeResults | { of: "probe"; passages: ProbePassage[] } | { of: "nothing" };

export function resultsOf({ criteria, report }: Pick<ShownRun, "criteria" | "report">): Results {
  if (report === null) return { of: "nothing" };
  if ("answer" in report) {
    const { answer, recommendation, evidence } = report;
    const passages = [
      { heading: "Answer", text: answer },
      { heading: "Recommendation", text: recommendation },
      { heading: "Evidence", text: evidence },
    ];
    return { of: "probe", passages };
  }
  const texts = new Map(criteria.map(({ id, text }) => [id, text]));
  const judged = report.criteria.map((verdict): Finding => {
    const { id } = verdict;
    const text = texts.get(id) ?? id;
    return verdict.met ? { key: id, tone: "met", text, detail: verdict.evidence } : { key: id, tone: "unmet", text, detail: verdict.reason };
  });
  const followUps = report.follow_ups.map(({ title, why_not_now }, index): Finding => ({ key: `follow-up-${index}`, tone: "follow-up", text: title, detail: why_not_now }));
  const unmet = judged.filter(({ tone }) => tone === "unmet");
  const met = judged.filter(({ tone }) => tone === "met");
  return { of: "change", criteria: [...unmet, ...met], met: met.length, followUps };
}
