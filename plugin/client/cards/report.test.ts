import assert from "node:assert/strict";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { ACCEPTED, REPORT_TOOL } from "../../shared/report.ts";
import { numberOfPr, reportIn } from "./report.ts";

type ToolCall = Parameters<typeof reportIn>[0];

const calls = contract.report_calls.map(({ accepted_at, call }) => ({ accepted_at, call: call as ToolCall }));

function callWith(input: unknown): ToolCall {
  const { call } = calls.find(({ accepted_at }) => accepted_at !== null)!;
  return { ...call, detail: { ...call.detail, input } } as ToolCall;
}

test("a report's tool and its acceptance are named as the CLI expects them", () => {
  assert.ok(contract.tools.includes(REPORT_TOOL));
  assert.equal(ACCEPTED, contract.accepted);
});

test("a report is shown exactly if the CLI counts it as accepted", () => {
  for (const { accepted_at, call } of calls) {
    const expected = accepted_at === null || call.detail.type !== "unknown" ? null : call.detail.input;
    assert.deepEqual(reportIn(call), expected, JSON.stringify(call));
  }
});

test("every report that the tool accepts is shown whole", () => {
  for (const { input } of contract.reports) assert.deepEqual(reportIn(callWith(input)), input);
});

test("a PR's address may have space around it, as the tool allows", () => {
  const { input } = contract.reports[0]!;
  const pr = "https://github.com/me/site/pull/41";
  for (const padded of [` ${pr}`, `${pr}\n`]) assert.deepEqual(reportIn(callWith({ ...input, pr: padded })), { ...input, pr });
});

test("a report without the expected form is not shown", () => {
  const { input } = contract.reports[0]!;
  const garbled = [null, undefined, "Done", {}, { ...input, outcome: "great" }, { ...input, criteria: "c1" }, { ...input, criteria: [{ id: "c1", met: true }] }, { ...input, pr: "javascript:alert(1)" }];
  for (const other of garbled) assert.equal(reportIn(callWith(other)), null, JSON.stringify(other));
});

test("a PR goes by its number, if its address has one", () => {
  assert.equal(numberOfPr("https://github.com/me/site/pull/41"), "41");
  assert.equal(numberOfPr("https://github.com/me/site/pull/41/files"), "41");
  assert.equal(numberOfPr("https://example.com/changes"), null);
});
