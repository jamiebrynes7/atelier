import type { PluginTimelineTransformerContribution } from "@getpaseo/plugin/client";
import { z } from "zod";
import { ACCEPTED, type Report, report, REPORT_TOOL } from "../../shared/report.ts";

type ToolCall = Parameters<PluginTimelineTransformerContribution<"tool_call">["transform"]>[0]["item"];

const LONGER_NAME = new RegExp(`(?:^|[^a-zA-Z0-9])${REPORT_TOOL}$`);
const PR_NUMBER = /\/pull\/(\d+)/;
const time = z.iso.datetime({ offset: true });

export function reportIn({ name, mcp, status, detail }: ToolCall): Report | null {
  const isReport = mcp ? mcp.tool === REPORT_TOOL : LONGER_NAME.test(name);
  if (!isReport || status !== "completed" || detail.type !== "unknown" || !isAcceptance(detail.output)) return null;
  return report.safeParse(detail.input).data ?? null;
}

function isAcceptance(output: unknown): boolean {
  if (typeof output === "string") {
    const text = output.trim();
    return text.startsWith(ACCEPTED) && time.safeParse(text.slice(ACCEPTED.length)).success;
  }
  return typeof output === "object" && output !== null && Object.values(output).some(isAcceptance);
}

export function numberOfPr(pr: string): string | null {
  return PR_NUMBER.exec(pr)?.[1] ?? null;
}
