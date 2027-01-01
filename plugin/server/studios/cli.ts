import { execFile } from "node:child_process";
import type { z } from "zod";
import type { Answer } from "../../shared/answers.ts";

const PROGRAM = "atelier";
const TIMEOUT_MS = 20_000;
const MAX_OUTPUT_BYTES = 64 * 1024 * 1024;

interface Question<Schema extends z.ZodType> {
  studio: string;
  args: readonly string[];
  operands?: readonly string[];
  prints: Schema;
  what: string;
  patienceMs?: number;
}

export interface Ended<Value> {
  value: Value;
  trouble: string | null;
}

interface Printed {
  output: string;
  failure: CliFailure | null;
}

export class CliFailure extends Error {
  readonly mayHaveWorked: boolean;

  constructor(message: string, { mayHaveWorked }: { mayHaveWorked: boolean }) {
    super(message);
    this.mayHaveWorked = mayHaveWorked;
  }
}

export async function ask<Schema extends z.ZodType>(question: Question<Schema>): Promise<Answer<z.output<Schema>>> {
  try {
    return { status: "read", value: await call(question) };
  } catch (cause) {
    return { status: "failed", error: cause instanceof Error ? cause.message : String(cause) };
  }
}

export async function call<Schema extends z.ZodType>(question: Question<Schema>): Promise<z.output<Schema>> {
  const { output, failure } = await run(question);
  if (failure) throw failure;
  return readable(output, question);
}

export async function callToItsEnd<Schema extends z.ZodType>(question: Question<Schema>): Promise<Ended<z.output<Schema>>> {
  const { output, failure } = await run(question);
  if (failure && (failure.mayHaveWorked || output.trim() === "")) throw failure;
  return { value: readable(output, question), trouble: failure && failure.message };
}

function readable<Schema extends z.ZodType>(output: string, { prints, what }: Question<Schema>): z.output<Schema> {
  try {
    return prints.parse(JSON.parse(output));
  } catch {
    throw new CliFailure(`${PROGRAM} printed ${what} that can't be read`, { mayHaveWorked: true });
  }
}

function run({ studio, args, operands = [], patienceMs = TIMEOUT_MS }: Question<z.ZodType>): Promise<Printed> {
  const all = [...args, "--json", "--studio", studio, ...(operands.length > 0 ? ["--", ...operands] : [])];
  return new Promise((resolve) => {
    execFile(PROGRAM, all, { timeout: patienceMs, killSignal: "SIGKILL", maxBuffer: MAX_OUTPUT_BYTES }, (error, output, stderr) => {
      const failure = error && new CliFailure(reasonFor(error, stderr, patienceMs), { mayHaveWorked: Boolean(error.killed || error.signal) });
      resolve({ output, failure });
    });
  });
}

function reasonFor(error: { code?: string | number | null; killed?: boolean; message: string }, stderr: string, patienceMs: number): string {
  if (error.code === "ENOENT") return `${PROGRAM} is not on the PATH of Paseo's daemon`;
  if (error.killed) return `${PROGRAM} took longer than ${patienceMs / 1000} seconds`;
  return stderr.trim() || error.message;
}
