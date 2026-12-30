import { execFile } from "node:child_process";
import { type Answer, overview } from "../../shared/studios.ts";

const PROGRAM = "atelier";
const TIMEOUT_MS = 20_000;
const MAX_OUTPUT_BYTES = 64 * 1024 * 1024;

export async function overviewOf(directory: string): Promise<Answer> {
  try {
    const printed = await atelier(["overview", "--json", "--studio", directory]);
    return { status: "read", overview: overview.parse(JSON.parse(printed)) };
  } catch (cause) {
    return { status: "failed", error: cause instanceof RunFailed ? cause.message : `${PROGRAM} printed an overview that can't be read` };
  }
}

class RunFailed extends Error {}

function atelier(args: string[]): Promise<string> {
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
