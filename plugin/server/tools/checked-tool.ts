import { type AgentToolContext, type AgentToolDefinition, type AgentToolResult, defineAgentTool } from "@getpaseo/plugin/server";
import { z } from "zod";
import type { Notes } from "../../shared/notes.ts";
import { ACCEPTED } from "../../shared/report.ts";
import { storeNotes } from "../notes/store.ts";

export type Fields = Record<string, unknown>;

export interface CheckedTool<Shape extends z.ZodRawShape> {
  name: string;
  title: string;
  description: string;
  fields: Shape;
  problemsAcrossFields?: (input: Fields) => string[];
  whenAccepted: (input: z.output<z.ZodObject<Shape, z.core.$strict>>, context: AgentToolContext) => Promise<AgentToolResult>;
}

export type NotingTool = Omit<CheckedTool<Record<string, z.ZodType>>, "whenAccepted"> & {
  notesWhenAccepted: (input: Fields, at: string) => Partial<Notes>;
};

export const MAX_INPUT_LENGTH = 32_000;

export const text = z.string().regex(/\S/, "must not be blank");

export function notingTool({ notesWhenAccepted, ...tool }: NotingTool): AgentToolDefinition {
  return checkedTool({
    ...tool,
    async whenAccepted(input, { agent, paseo }) {
      const at = new Date().toISOString();
      await storeNotes(paseo, agent, notesWhenAccepted(input, at));
      return { text: `${ACCEPTED}${at}` };
    },
  });
}

export function checkedTool<Shape extends z.ZodRawShape>({ name, title, description, fields, problemsAcrossFields, whenAccepted }: CheckedTool<Shape>): AgentToolDefinition {
  const schema = z.strictObject(fields);
  return defineAgentTool({
    name,
    title,
    description,
    input: advertised(fields),
    async execute(input, context) {
      const { data, error } = schema.safeParse(input);
      const problems = [...tooLong(input), ...(error?.issues.map(described) ?? []), ...(problemsAcrossFields?.(input) ?? [])];
      if (!data || problems.length > 0) {
        return { isError: true, text: ["Refused. Correct this and call the tool again:", ...problems.map((problem) => `- ${problem}`)].join("\n") };
      }
      return whenAccepted(data, context);
    },
  });
}

function tooLong(input: Fields): string[] {
  const length = JSON.stringify(input).length;
  return length > MAX_INPUT_LENGTH
    ? [`the input has ${length} characters, and Paseo's chat keeps only part of a call that long; shorten it to at most ${MAX_INPUT_LENGTH}`]
    : [];
}

function advertised(fields: z.ZodRawShape) {
  return z.looseObject(
    Object.fromEntries(Object.entries(fields).map(([name, field]) => [name, z.union([field, z.unknown()]).optional()])),
  );
}

function described({ path, message }: z.core.$ZodIssue): string {
  return path.length > 0 ? `${z.core.toDotPath(path)}: ${message}` : message;
}
