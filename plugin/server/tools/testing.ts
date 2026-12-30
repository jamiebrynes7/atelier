import type { AgentToolContext, AgentToolDefinition } from "@getpaseo/plugin/server";
import { z } from "zod";
import { FakePaseo } from "../notes/testing.ts";

export async function call(tool: AgentToolDefinition, input: unknown, paseo = new FakePaseo()) {
  const servedByPaseo = z.fromJSONSchema(z.toJSONSchema(tool.input, { io: "input" }) as Parameters<typeof z.fromJSONSchema>[0]);
  const received = tool.input.parse(servedByPaseo.parse(input));
  const { isError = false, text = "" } = await tool.execute(received, { agent: { id: "a" }, paseo: paseo.api } as AgentToolContext);
  return { isError, text };
}

export async function problems(tool: AgentToolDefinition, input: unknown): Promise<string[]> {
  const { isError, text } = await call(tool, input);
  const [heading, ...listed] = text.split("\n");
  if (!isError) return [];
  if (!heading?.startsWith("Refused")) throw new Error(`not a refusal: ${text}`);
  return listed.map((line) => line.replace(/^- /, ""));
}

type Schema = z.core.JSONSchema.JSONSchema;

const LOOKED_INTO = ["properties", "items", "anyOf", "allOf", "enum", "type", "additionalProperties"];
const WITHOUT_PARTS = ["$schema", "description", "required", "pattern", "format", "minLength", "maxLength"];
const UNDERSTOOD = [...LOOKED_INTO, ...WITHOUT_PARTS];

export function untested(tool: AgentToolDefinition, samples: unknown[]): string[] {
  const tested = new Set(samples.flatMap((sample) => partsOfSample(sample)));
  const parts = partsOfSchema(z.toJSONSchema(tool.input, { io: "input" }) as Schema);
  return [...new Set(parts)].filter((part) => !tested.has(part));
}

function partsOfSample(value: unknown, at = ""): string[] {
  if (Array.isArray(value)) return value.flatMap((entry) => partsOfSample(entry, `${at}[]`));
  if (typeof value !== "object" || value === null) return [valueAt(at, value)];
  return Object.entries(value).flatMap(([name, field]) => [`${at}.${name}`, ...partsOfSample(field, `${at}.${name}`)]);
}

function partsOfSchema(schema: Schema, at = ""): string[] {
  const unknown = Object.keys(schema).filter((keyword) => !UNDERSTOOD.includes(keyword));
  if (unknown.length > 0) throw new Error(`"${at}" has a schema with ${unknown.join(", ")}, which this doesn't look into`);
  const { properties = {}, items, anyOf = [], allOf = [], enum: values = [], type, additionalProperties: others = false } = schema;
  if (at !== "" && others !== false) throw new Error(`"${at}" takes any field, and the CLI ignores those it doesn't know`);
  return [
    ...Object.entries(properties).flatMap(([name, field]) => [`${at}.${name}`, ...partsOfSchema(field as Schema, `${at}.${name}`)]),
    ...(items ? partsOfSchema(items as Schema, `${at}[]`) : []),
    ...[...anyOf, ...allOf].flatMap((part) => partsOfSchema(part as Schema, at)),
    ...values.map((value) => valueAt(at, value)),
    ...(type === "null" ? [valueAt(at, null)] : []),
  ];
}

function valueAt(at: string, value: unknown): string {
  return `${at} = ${JSON.stringify(value)}`;
}
