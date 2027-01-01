import type { PluginServerContext } from "@getpaseo/plugin/server";
import { z } from "zod";
import type { Outcome } from "../../shared/capture.ts";
import { call } from "../studios/cli.ts";
import { studiosAmong } from "../studios/find.ts";
import { messageOf } from "../errors.ts";
import { Filing } from "./filing.ts";
import { captureTool, type Choices, promptFor } from "./tool.ts";
import type { Writers } from "./writer.ts";

export const TIME_LIMIT_MS = 60_000;

const settings = z.object({ capture: z.object({ provider: z.string().nullable(), model: z.string().nullable() }) });
const kinds = z.object({ kinds: z.array(z.object({ name: z.string(), description: z.string() })) });
const repositories = z.object({ repositories: z.array(z.object({ name: z.string() })) });

export async function capture(text: string, paseo: PluginServerContext["paseo"], writers: Writers): Promise<Outcome> {
  let limit: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<void>((resolve) => {
    limit = setTimeout(resolve, TIME_LIMIT_MS);
  });
  try {
    const studio = await onlyStudio(paseo);
    const [{ provider, model }, choices] = await Promise.all([settingsOf(studio), choicesIn(studio)]);
    const filing = new Filing(studio, text);
    if (provider === null) {
      filing.asTyped("atelier.toml names no provider, under [capture] or [worker]");
      return await filing.outcome;
    }
    const writer = writers.start({ provider, model }, captureTool(filing, choices), promptFor(text, choices));
    void writer.ended.then((reason) => filing.asTyped(reason));
    void late.then(() => filing.asTyped("The agent took longer than a minute"));
    const outcome = await filing.outcome;
    void writers.discard(writer);
    return outcome;
  } catch (cause) {
    return { status: "not filed", reason: messageOf(cause), mayBeFiled: false };
  } finally {
    clearTimeout(limit);
  }
}

async function onlyStudio(paseo: PluginServerContext["paseo"]): Promise<string> {
  const studios = await studiosAmong((await paseo.projects.list()).projects);
  const [studio, ...others] = studios;
  if (!studio) throw new Error("None of Paseo's projects is a studio");
  if (others.length > 0) throw new Error(`There are several studios: ${studios.map(({ name }) => name).join(", ")}`);
  return studio.directory;
}

async function settingsOf(studio: string) {
  return (await call({ studio, args: ["studio", "show"], prints: settings, what: "settings" })).capture;
}

async function choicesIn(studio: string): Promise<Choices> {
  const [listed, registered] = await Promise.all([
    call({ studio, args: ["kind", "list"], prints: kinds, what: "kinds" }),
    call({ studio, args: ["repository", "list"], prints: repositories, what: "repositories" }),
  ]);
  return { kinds: listed.kinds, repositories: registered.repositories.map(({ name }) => name) };
}
