import { z } from "zod";

export const REPORT_TOOL = "atelier_report";
export const ACCEPTED = "Accepted at ";
export const COMPLETED = "completed";
export const CHANGE_OUTCOMES = [COMPLETED, "rejected", "failed"] as const;
export const PROBE_OUTCOMES = ["answered", "failed"] as const;

const verdict = z.discriminatedUnion("met", [
  z.object({ id: z.string(), met: z.literal(true), evidence: z.string() }),
  z.object({ id: z.string(), met: z.literal(false), reason: z.string() }),
]);

export const change = z.object({
  outcome: z.enum(CHANGE_OUTCOMES),
  pr: z.string().trim().regex(/^https?:\/\//i).nullable(),
  summary: z.string(),
  criteria: z.array(verdict),
  decisions: z.array(z.string()),
  follow_ups: z.array(z.object({ title: z.string(), why_not_now: z.string() })),
});

export const probe = z.object({
  outcome: z.enum(PROBE_OUTCOMES),
  answer: z.string(),
  evidence: z.string(),
  recommendation: z.string(),
});

export const report = z.union([change, probe]);

export type Report = z.output<typeof report>;
