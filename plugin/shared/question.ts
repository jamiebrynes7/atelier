import type { PluginAgentSnapshot } from "@getpaseo/plugin";

const MAX_LENGTH = 200;

type Pending = PluginAgentSnapshot["pendingPermissions"][number];

export function questionTextOf(pending: Pending): string {
  const text = pending.kind === "question" ? (pending.title ?? pending.name) : `Allow: ${subjectOf(pending)}`;
  return text.replace(/\s+/g, " ").trim().slice(0, MAX_LENGTH);
}

function subjectOf({ name, title, detail }: Pending): string {
  switch (detail?.type) {
    case "shell":
      return detail.command;
    case "read":
    case "edit":
    case "write":
      return `${name} ${detail.filePath}`;
    case "search":
      return `${name} ${detail.query}`;
    case "fetch":
      return `${name} ${detail.url}`;
    default:
      return title ?? name;
  }
}
