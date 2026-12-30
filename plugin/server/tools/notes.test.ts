import assert from "node:assert/strict";
import { test } from "node:test";
import type { AgentToolDefinition } from "@getpaseo/plugin/server";
import contract from "../../contract.json" with { type: "json" };
import { FakePaseo } from "../notes/testing.ts";
import { report } from "./report.ts";
import { request, requestDone } from "./request.ts";
import { call } from "./testing.ts";
import type { Worker } from "./worker.ts";

const [FIRST, SECOND] = [{ kind: "question", ask: " Which one? " }, { kind: "decision", ask: "Which layout?" }];
const { kind, criteria, input: REPORT } = contract.reports[0]!;
const reportTool = report({ kind: kind as Worker["kind"], criteria });

const timeIn = (text: string) => text.slice(contract.accepted.length);

test("the open request is the newest accepted one, until it is done", async () => {
  const paseo = new FakePaseo();
  const { text } = await call(request, FIRST, paseo);
  assert.deepEqual(paseo.notes.request, { ask: "Which one?", requested_at: timeIn(text) });
  await call(request, SECOND, paseo);
  assert.equal(paseo.notes.request?.ask, "Which layout?");
  await call(requestDone, {}, paseo);
  assert.equal(paseo.notes.request, null);
});

const made: Record<string, (ask?: string) => readonly [AgentToolDefinition, unknown]> = {
  atelier_request: (ask) => [request, { kind: "question", ask }],
  atelier_request_done: () => [requestDone, {}],
  atelier_report: () => [reportTool, REPORT],
};

test("what is open after a few calls is what the CLI reads from the chat", async () => {
  for (const { calls, open } of contract.open_requests) {
    const paseo = new FakePaseo();
    for (const { tool: name, ask } of calls) {
      const [tool, input] = made[name]!(ask);
      assert.ok(!(await call(tool, input, paseo)).isError);
    }
    assert.equal(paseo.notes.request?.ask ?? null, open, JSON.stringify(calls));
  }
});

test("a report closes the request and says that the worker has handed over", async () => {
  const paseo = new FakePaseo();
  await call(request, FIRST, paseo);
  assert.equal(paseo.notes.report, null);
  const { text } = await call(reportTool, REPORT, paseo);
  assert.deepEqual([paseo.notes.request, paseo.notes.report], [null, { reported_at: timeIn(text) }]);
});

test("a refused call changes nothing", async () => {
  const paseo = new FakePaseo();
  await call(request, FIRST, paseo);
  const before = paseo.notes;
  for (const [tool, input] of [[request, { kind: "review", ask: "Look" }], [requestDone, { ask: "x" }], [reportTool, {}]] as const) {
    assert.ok((await call(tool, input, paseo)).isError);
  }
  assert.deepEqual(paseo.notes, before);
});

test("a call that can't be stored is accepted all the same, and logged", async (t) => {
  const errors = t.mock.method(console, "error", () => {}).mock;
  const paseo = new FakePaseo();
  paseo.refusesMetadata = true;
  for (const [tool, input] of [[request, FIRST], [requestDone, {}], [reportTool, REPORT]] as const) {
    const { isError, text } = await call(tool, input, paseo);
    assert.ok(!isError && text.startsWith(contract.accepted), text);
  }
  assert.equal(errors.callCount(), 3);
});
