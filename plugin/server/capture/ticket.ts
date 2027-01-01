import { z } from "zod";
import type { FiledTicket } from "../../shared/capture.ts";
import { call } from "../studios/cli.ts";

export const MAX_TITLE_LENGTH = 80;
export const UNDECIDED = "idea";

export interface Draft {
  title: string;
  body: string;
  kind: string;
  repositories: readonly string[];
}

export interface WriteUp extends Omit<Draft, "body"> {
  description: string;
}

const added = z.object({ id: z.string(), title: z.string(), kind: z.string(), body: z.string() });

export function addDraft(studio: string, { title, body, kind, repositories }: Draft): Promise<FiledTicket> {
  const args = ["ticket", "add", `--kind=${kind}`, ...repositories.map((name) => `--repo=${name}`), `--body=${body}`];
  return call({ studio, args, operands: [title], prints: added, what: "a ticket" });
}

export function draftOf({ description, repositories, ...writeUp }: WriteUp, text: string): Draft {
  return { ...writeUp, body: bodyWithOriginal(description, text), repositories: [...new Set(repositories)] };
}

export function draftAsTyped(text: string): Draft {
  return { title: startOf(text), body: withLineBreaks(text), kind: UNDECIDED, repositories: [] };
}

export function bodyWithOriginal(description: string, text: string): string {
  const original = withLineBreaks(text);
  return `${description.trim()}\n\n*As captured:*${original.includes("\n") ? "\n\n" : " "}${original}`;
}

function withLineBreaks(text: string): string {
  return text.replace(/\r\n?/g, "\n").replace(/(?<=\S)[ \t]*\n(?=[ \t]*\S)/g, "  \n");
}

function startOf(text: string): string {
  const [line = ""] = text.split(/[\r\n\u2028\u2029]+/).filter((line) => /\S/.test(line));
  const characters = [...line.replace(/[\s\p{Cc}]+/gu, " ").trim()];
  if (characters.length <= MAX_TITLE_LENGTH) return characters.join("");
  const start = characters.slice(0, MAX_TITLE_LENGTH - 1).join("");
  return `${start.replace(/(?<=\S) \S*$/, "")}…`;
}
