import { type AgentToolDefinition, defineAgentTool } from "@getpaseo/plugin/server";
import { z } from "zod";
import type { Notes } from "../../shared/notes.ts";
import { storeNotes } from "../notes/store.ts";

export type Fields = Record<string, unknown>;

export interface CheckedTool {
  name: string;
  title: string;
  description: string;
  fields: Record<string, z.ZodType>;
  problemsAcrossFields?: (input: Fields) => string[];
  notesWhenAccepted: (input: Fields, at: string) => Partial<Notes>;
}

export const MAX_INPUT_LENGTH = 32_000;

export const text = z.string().regex(/\S/, "must not be blank");

export function checkedTool({ name, title, description, fields, problemsAcrossFields, notesWhenAccepted }: CheckedTool): AgentToolDefinition {
  const schema = z.strictObject(fields);
  return defineAgentTool({
    name,
    title,
    description,
    input: advertised(fields),
    async execute(input, { agent, paseo }) {
      const problems = [...tooLong(input), ...(schema.safeParse(input).error?.issues.map(described) ?? []), ...(problemsAcrossFields?.(input) ?? [])];
      if (problems.length > 0) {
        return { isError: true, text: ["Refused. Correct this and call the tool again:", ...problems.map((problem) => `- ${problem}`)].join("\n") };
      }
      const at = new Date().toISOString();
      await storeNotes(paseo, agent, notesWhenAccepted(input, at));
      return { text: `Accepted at ${at}` };
    },
  });
}

function tooLong(input: Fields): string[] {
  const length = JSON.stringify(input).length;
  return length > MAX_INPUT_LENGTH
    ? [`the input has ${length} characters, and Paseo's chat keeps only part of a call that long; shorten it to at most ${MAX_INPUT_LENGTH}`]
    : [];
}

function advertised(fields: Record<string, z.ZodType>) {
  return z.looseObject(
    Object.fromEntries(Object.entries(fields).map(([name, field]) => [name, z.union([field, z.unknown()]).optional()])),
  );
}

function described({ path, message }: z.core.$ZodIssue): string {
  return path.length > 0 ? `${z.core.toDotPath(path)}: ${message}` : message;
}
