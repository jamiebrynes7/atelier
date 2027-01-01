import type { Thread } from "../grouping.ts";
import type { Notice } from "./jobs.ts";

export async function archiveAll(threads: readonly Thread[], archive: (thread: Thread) => Promise<unknown>): Promise<Notice | null> {
  const results = await Promise.allSettled(threads.map(archive));
  const failures = results.flatMap((result, index) => (result.status === "rejected" ? [{ title: threads[index]!.title, cause: result.reason as unknown }] : []));
  const [first] = failures;
  if (!first) return null;
  const reason = first.cause instanceof Error ? first.cause.message : String(first.cause);
  const names = failures.map(({ title }) => `“${title}”`).join(", ");
  return { text: `${names} could not be archived: ${reason}`, tone: "error" };
}
