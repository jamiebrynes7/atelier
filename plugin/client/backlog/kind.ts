import type { ListedKind } from "../../shared/backlog.ts";

const COLORS: ReadonlyMap<string, string> = new Map([
  ["red", "#dc5050"],
  ["orange", "#d9742b"],
  ["yellow", "#b08a12"],
  ["green", "#3b9a57"],
  ["teal", "#149a9a"],
  ["blue", "#3b93e8"],
  ["purple", "#9a6bea"],
  ["pink", "#d6589c"],
]);

const UNKNOWN = { icon: "tag", color: "gray" };

export interface KindLook {
  icon: string;
  color: string | null;
}

export function lookOfKind(kinds: readonly ListedKind[], name: string): KindLook {
  const { icon, color } = kinds.find((kind) => kind.name === name) ?? UNKNOWN;
  return { icon: componentNameOf(icon), color: COLORS.get(color) ?? null };
}

function componentNameOf(icon: string): string {
  return icon
    .split("-")
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1))
    .join("");
}
