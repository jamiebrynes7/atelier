import assert from "node:assert/strict";
import { test } from "node:test";
import type { PluginAgentSnapshot } from "@getpaseo/plugin";
import { questionTextOf } from "./question.ts";

type Pending = PluginAgentSnapshot["pendingPermissions"][number];

const pending = (changes: Partial<Pending>): Pending => ({ id: "p", provider: "claude", name: "Bash", kind: "tool", ...changes });

test("a question is shown as asked, and a permission says what is to be allowed", () => {
  const cases: [Partial<Pending>, string][] = [
    [{ kind: "question", name: "AskUserQuestion", title: "Which colour?" }, "Which colour?"],
    [{ kind: "question", name: "AskUserQuestion" }, "AskUserQuestion"],
    [{ detail: { type: "shell", command: "touch made.txt" } }, "Allow: touch made.txt"],
    [{ detail: { type: "shell", command: "cd site &&\n  make" } }, "Allow: cd site && make"],
    [{ name: "Write", detail: { type: "write", filePath: "a.txt", content: "hi" } }, "Allow: Write a.txt"],
    [{ name: "WebFetch", detail: { type: "fetch", url: "https://example.com" } }, "Allow: WebFetch https://example.com"],
    [{ name: "Grep", detail: { type: "search", query: "TODO" } }, "Allow: Grep TODO"],
    [{ name: "ExitPlanMode", kind: "plan", title: "Plan" }, "Allow: Plan"],
    [{ name: "mcp__site__deploy", detail: { type: "unknown", input: {}, output: null } }, "Allow: mcp__site__deploy"],
  ];
  for (const [request, text] of cases) assert.equal(questionTextOf(pending(request)), text);
});

test("a long command is cut", () => {
  assert.equal(questionTextOf(pending({ detail: { type: "shell", command: "x".repeat(5_000) } })).length, 200);
});
