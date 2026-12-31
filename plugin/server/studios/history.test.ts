import assert from "node:assert/strict";
import path from "node:path";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { CAUSES, event, OUTCOMES, run } from "../../shared/history.ts";
import { fileOf, historyOf, runOf } from "./history.ts";
import { FakeStudio } from "./testing.ts";

const { history, shown_runs, located } = contract;

test("every kind of event that the CLI prints is known, and another is kept by its name", async (t) => {
  const studio = await FakeStudio.create(t);
  await studio.print(history);
  const answer = await historyOf(studio.root, located.id);
  assert.ok(answer.status === "read");
  const { events, unreadable, isComplete } = answer.value;
  assert.deepEqual([unreadable, isComplete], [1, false]);
  const printed = history.events.map(({ kind, time }) => (kind === "teleported" ? { kind: "unknown", time, name: kind } : { kind, time }));
  assert.deepEqual(events.map((read) => (read.kind === "unknown" ? read : { kind: read.kind, time: read.time })), printed);
  assert.deepEqual(new Set(events.map(({ kind }) => kind)), new Set(event.options.map((option) => option.shape.kind.value)));
  assert.deepEqual(await studio.calls(), [`ticket history ${located.id} --json --studio ${studio.root}`]);
});

test("the details of events are read", async (t) => {
  const studio = await FakeStudio.create(t);
  await studio.print(history);
  const answer = await historyOf(studio.root, located.id);
  assert.ok(answer.status === "read");
  const found = (kind: string) => answer.value.events.filter((listed) => listed.kind === kind).map(({ time, kind, ...details }) => details);
  assert.deepEqual(found("run_started")[1], { run: "t-7k2m-02", run_kind: "change", repository: "site", continues: "t-7k2m-01", because: "ci" });
  assert.deepEqual(new Set(found("run_started").flatMap((details) => ("because" in details ? [details.because] : []))), new Set(CAUSES));
  assert.deepEqual(new Set(found("run_ended").map((details) => "outcome" in details && details.outcome)), new Set(OUTCOMES));
  assert.deepEqual(found("reported"), [{ run: "t-7k2m-01", met: 2, total: 3 }]);
  assert.deepEqual(found("request_opened"), [{ run: "t-7k2m-01", ask: "Review the change", link: "obelus://session/ob-4k2m9x" }]);
  assert.deepEqual(found("ci_failed"), [{ run: "t-7k2m-01", link: "https://github.com/me/site/runs/1" }]);
  assert.deepEqual(found("run_ended")[0], { run: "t-7k2m-01", outcome: "landed" });
});

test("an event with a value that isn't known keeps its run", () => {
  const of = { time: "2026-12-30T10:00:00Z", run: "t-1-02" };
  const started = { kind: "run_started", ...of, run_kind: "change", repository: "site", continues: "t-1-01" };
  assert.deepEqual(event.parse({ ...started, because: "boredom" }), { ...started, because: "unknown" });
  assert.deepEqual(event.parse({ ...started, run_kind: "survey" }), { ...started, run_kind: "unknown" });
  assert.deepEqual(event.parse({ kind: "run_ended", ...of, outcome: "sold" }), { kind: "run_ended", ...of, outcome: "unknown" });
});

test("a run is read with its worker, criteria and report", async (t) => {
  const studio = await FakeStudio.create(t);
  for (const shown of shown_runs) {
    await studio.print(shown);
    assert.deepEqual(await runOf(studio.root, shown.id), { status: "read", value: run.parse(shown) });
  }
  assert.equal(run.parse(shown_runs[0]).worker?.agent, shown_runs[0]!.worker!.agent);
});

test("the file of a ticket is found in the studio", async (t) => {
  const studio = await FakeStudio.create(t);
  await studio.print(located);
  assert.deepEqual(await fileOf(studio.root, located.id), { status: "read", value: path.join(studio.root, located.path) });
  assert.deepEqual(await studio.calls(), [`ticket show ${located.id} --json --studio ${studio.root}`]);
});

test("each question gives the CLI's error, and its own if the answer can't be read", async (t) => {
  const studio = await FakeStudio.create(t);
  const questions = [
    [historyOf, "a history"],
    [runOf, "a run"],
    [fileOf, "a ticket"],
  ] as const;
  for (const [ask, what] of questions) {
    await studio.install('console.error("atelier: no such ticket"); process.exit(1);');
    assert.deepEqual(await ask(studio.root, "t-1"), { status: "failed", error: "atelier: no such ticket" });
    await studio.install('console.log("[]");');
    assert.deepEqual(await ask(studio.root, "t-1"), { status: "failed", error: `atelier printed ${what} that can't be read` });
  }
});
