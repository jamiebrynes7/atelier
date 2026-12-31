import { execFile } from "node:child_process";
import type { z } from "zod";
import type { Answer } from "../../shared/answers.ts";

const PROGRAM = "atelier";
const TIMEOUT_MS = 20_000;
const MAX_OUTPUT_BYTES = 64 * 1024 * 1024;

interface Question<Schema extends z.ZodType> {
  studio: string;
  args: readonly string[];
  prints: Schema;
  what: string;
}

export async function ask<Schema extends z.ZodType>({ studio, args, prints, what }: Question<Schema>): Promise<Answer<z.output<Schema>>> {
  try {
    const printed = await run([...args, "--json", "--studio", studio]);
    return { status: "read", value: prints.parse(JSON.parse(printed)) };
  } catch (cause) {
    return { status: "failed", error: cause instanceof RunFailed ? cause.message : `${PROGRAM} printed ${what} that can't be read` };
  }
}

class RunFailed extends Error {}

function run(args: string[]): Promise<string> {
  return new Promise((resolve, reject) => {
    execFile(PROGRAM, args, { timeout: TIMEOUT_MS, killSignal: "SIGKILL", maxBuffer: MAX_OUTPUT_BYTES }, (error, stdout, stderr) => {
      if (error) reject(new RunFailed(reasonFor(error, stderr)));
      else resolve(stdout);
    });
  });
}

function reasonFor(error: { code?: string | number | null; killed?: boolean; message: string }, stderr: string): string {
  if (error.code === "ENOENT") return `${PROGRAM} is not on the PATH of Paseo's daemon`;
  if (error.killed) return `${PROGRAM} took longer than ${TIMEOUT_MS / 1000} seconds`;
  return stderr.trim() || error.message;
}
