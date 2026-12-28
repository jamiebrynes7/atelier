import type { AgentToolContext, AgentToolDefinition } from "@getpaseo/plugin/server";
import { z } from "zod";

export async function call(tool: AgentToolDefinition, input: unknown) {
  const servedByPaseo = z.fromJSONSchema(z.toJSONSchema(tool.input, { io: "input" }) as Parameters<typeof z.fromJSONSchema>[0]);
  const received = tool.input.parse(servedByPaseo.parse(input));
  const { isError = false, text = "" } = await tool.execute(received, {} as AgentToolContext);
  return { isError, text };
}

export async function problems(tool: AgentToolDefinition, input: unknown): Promise<string[]> {
  const { isError, text } = await call(tool, input);
  const [heading, ...listed] = text.split("\n");
  if (!isError) return [];
  if (!heading?.startsWith("Refused")) throw new Error(`not a refusal: ${text}`);
  return listed.map((line) => line.replace(/^- /, ""));
}
