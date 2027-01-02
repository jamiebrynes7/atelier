import type { PluginTimelineTransformerContribution } from "@getpaseo/plugin/client";
import { z } from "zod";

type UserMessage = Parameters<PluginTimelineTransformerContribution<"user_message">["transform"]>[0]["item"];

export const brief = z.object({ text: z.string() });

export type Brief = z.output<typeof brief>;

const OPENING = /^# .+\n\nYou are carrying out run `[^`\n]+`, a (?:change|probe) in the repository /;

export function briefIn({ text, images = [] }: Pick<UserMessage, "text" | "images">): Brief | null {
  return images.length === 0 && OPENING.test(text) ? { text } : null;
}
