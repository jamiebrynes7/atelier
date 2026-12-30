import { defineSettings } from "@getpaseo/plugin";
import { z } from "zod";

export const OTHER_AGENTS = "other-agents";

export const sections = defineSettings({
  id: "sections",
  scope: "device",
  version: 1,
  schema: z.object({ expanded: z.array(z.string()).default([]) }),
});

export function toggled(expanded: string[], section: string): string[] {
  return expanded.includes(section) ? expanded.filter((other) => other !== section) : [...expanded, section];
}
