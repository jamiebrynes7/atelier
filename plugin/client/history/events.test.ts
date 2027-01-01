import assert from "node:assert/strict";
import { test } from "node:test";
import type { Event } from "../../shared/history.ts";
import { type Action, folded, rowsOf, type RunNeed, summaryOf, withRepository } from "./events.ts";
import { events, timeOf } from "./testing.ts";

const PR = "https://github.com/me/site/pull/41";
const CHAT: Action = { opens: "chat", run: "t-1-01" };
const RESULTS: Action = { opens: "results", run: "t-1-01", reportedAt: timeOf(1) };
const link = (url: string): Action => ({ opens: "link", url });
const texts = (listed: readonly Event[], need: RunNeed | null = null) => rowsOf(listed, need).map(withRepository);
const second = { run: "t-1-02" };
const third = { run: "t-1-03" };

test("each event reads and opens what the spec's table says", () => {
  const cases: [Event[], string, Action | null][] = [
    [events("run_started"), "Started", CHAT],
    [events(["run_started", { run: "t-1-02" }]), "Run 2 started", { opens: "chat", run: "t-1-02" }],
    [events(["run_started", { run_kind: "probe" }]), "Probe started", CHAT],
    [events("run_started", "request_opened"), "Check the import screen", CHAT],
    [events("run_started", ["request_opened", { link: "obelus://session/1" }]), "Check the import screen", link("obelus://session/1")],
    [events("run_started", "request_closed"), "Check the import screen, done", CHAT],
    [events("run_started", "pr_opened"), "PR 41 opened", link(PR)],
    [events("run_started", "pr_merged"), "PR 41 merged", link(PR)],
    [events("run_started", "pr_closed"), "PR 41 closed", link(PR)],
    [events("run_started", "ci_passed"), "CI passed", link(`${PR}/checks`)],
    [events("run_started", "ci_failed"), "CI failed", link(`${PR}/checks`)],
    [events("run_started", "reported"), "Reported, 2 of 3 met", RESULTS],
    [events("run_started", ["reported", { met: 0, total: 0 }]), "Reported", RESULTS],
    [events("run_started", "answered"), "Answered", RESULTS],
    [events("run_started", "worker_failed"), "Worker failed", CHAT],
    [events("run_started", "worker_stopped"), "Worker stopped", CHAT],
    [events("leased", "run_started", ["leased", { thread: "b" }]), "New thread took over", null],
    [events("leased", "run_started", "handed_over"), "New thread took over", null],
    [events("run_started", "pr_opened", "status_changed"), "Ready to merge", link(PR)],
    [events("run_started", "status_changed"), "Ready to merge", null],
    [events("run_started", "unknown"), "teleported", null],
  ];
  for (const [listed, text, action] of cases) {
    const last = rowsOf(listed, null).at(-1);
    assert.deepEqual([last?.text, last?.action], [text, action]);
  }
});

test("a run that continues another says why", () => {
  const cases = { ci: "Fixing CI", conflict: "Resolving a conflict", gap: "Closing a gap", user: "Making your changes", gone: "New worker" } as const;
  for (const [because, text] of Object.entries(cases) as [keyof typeof cases, string][]) {
    const listed = events("run_started", "reported", ["run_started", { ...second, continues: "t-1-01", because }]);
    assert.deepEqual(texts(listed), ["Started", "Reported, 2 of 3 met", text]);
  }
});

test("a history starts at the first run, and leaves out what the table doesn't name", () => {
  const listed = events("created", "imported", "leased", "unknown", ["status_changed", { to: "ready" }], "run_started", "released", "leased", ["status_changed", { to: "ready" }]);
  assert.deepEqual(texts(listed), ["Started"]);
  assert.deepEqual(rowsOf(events("created", "leased"), null), []);
});

test("a thread takes over only from another one", () => {
  assert.deepEqual(texts(events("run_started", "leased")), ["Started"]);
  assert.deepEqual(texts(events("leased", "run_started", "released", "leased")), ["Started"]);
  assert.deepEqual(texts(events("leased", "run_started", "handed_over", ["leased", { thread: "b" }])), ["Started", "New thread took over"]);
  assert.deepEqual(texts(events("leased", "run_started", "handed_over", "leased")), ["Started", "New thread took over", "New thread took over"]);
});

test("a run that ended before a new one started is one event with its report", () => {
  const listed = events("run_started", "reported", "run_ended", "pr_closed", ["run_started", second], ["reported", second]);
  assert.deepEqual(texts(listed), ["Run 1 rejected", "Run 2 started", "Reported, 2 of 3 met"]);
  assert.deepEqual(rowsOf(listed, null)[0]?.action, RESULTS);
  assert.equal(rowsOf(events("run_started", ["run_ended", { outcome: "abandoned" }], ["run_started", second]), null)[0]?.action, null);
});

test("an ended run says how it ended", () => {
  const ending = (outcome: "landed" | "answered" | "rejected" | "failed" | "abandoned") => events("run_started", ["run_ended", { outcome }]);
  const next = events(["run_started", second]).map((event) => ({ ...event, time: timeOf(9) }));
  for (const outcome of ["rejected", "failed", "abandoned"] as const) {
    assert.deepEqual(texts(ending(outcome)), ["Started", `Run 1 ${outcome}`]);
    assert.deepEqual(texts([...ending(outcome), ...next]), [`Run 1 ${outcome}`, "Run 2 started"]);
  }
  assert.deepEqual(texts([...ending("landed"), ...next])[0], "Run 1 merged");
  assert.deepEqual(texts([...ending("answered"), ...next])[0], "Run 1 answered");
});

test("a ticket that goes on after a merge tells the merge and then its next run", () => {
  const other = `${PR}2`;
  const first = events("run_started", "pr_opened", "reported", "status_changed", ["run_ended", { outcome: "landed" }], ["status_changed", { to: "ready" }]);
  assert.deepEqual(texts(first), ["Started", "PR 41 opened", "Reported, 2 of 3 met", "Ready to merge", "PR 41 merged"]);
  const next = events(["run_started", second], ["pr_opened", { ...second, pr: other }], "status_changed", ["run_ended", { ...second, outcome: "landed" }], ["status_changed", { to: "ready" }], ["status_changed", { to: "done" }]);
  const both = [...first, ...next.map((event, index) => ({ ...event, time: timeOf(10 + index) }))];
  assert.deepEqual(texts(both), ["Run 1 merged", "Run 2 started", "PR 412 opened", "Ready to merge", "PR 412 merged"]);
});

test("a merge and an answer are told once", () => {
  const landed = ["run_ended", { outcome: "landed" }] as const;
  const merge = events("run_started", "pr_opened", [...landed]);
  assert.deepEqual(texts(merge), ["Started", "PR 41 opened", "PR 41 merged"]);
  assert.deepEqual(rowsOf(merge, null).at(-1)?.action, link(PR));
  assert.deepEqual(texts(events("run_started", "pr_merged", [...landed])), ["Started", "PR 41 merged"]);
  assert.deepEqual(texts(events("run_started", [...landed])), ["Started", "Merged"]);
  assert.deepEqual(texts(events("run_started", "answered", ["run_ended", { outcome: "answered" }])), ["Started", "Answered"]);
});

test("runs that continue each other are one story, which ends and folds as one", () => {
  const story = events("run_started", "ci_failed", ["run_started", { ...second, continues: "t-1-01", because: "ci" }], ["reported", second], "run_ended", ["run_ended", second]);
  assert.deepEqual(texts(story), ["Started", "CI failed", "Fixing CI", "Reported, 2 of 3 met", "Run 2 rejected"]);
  const followed = [...story, ...events(["run_started", third]).map((event) => ({ ...event, time: timeOf(9) }))];
  assert.deepEqual(texts(followed), ["Run 2 rejected", "Run 3 started"]);
  assert.deepEqual(rowsOf(followed, null)[0]?.action, { opens: "results", run: "t-1-02", reportedAt: timeOf(3) });
});

test("a continuation that failed to start doesn't end the run it was for", () => {
  const listed = events("run_started", ["run_started", { ...second, continues: "t-1-01", because: "gap" }], ["run_ended", { ...second, outcome: "failed" }], "ci_passed");
  assert.deepEqual(texts(listed), ["Started", "Closing a gap", "Run 2 failed", "CI passed"]);
});

test("a run that is still going isn't folded by one that starts beside it", () => {
  const board = { ...second, repository: "board" };
  assert.deepEqual(texts(events("run_started", ["run_started", board], ["reported", second])), ["Started · site", "Run 2 started · board", "Reported, 2 of 3 met · board"]);
});

test("a request is yellow until it is closed, replaced, reported or taken over", () => {
  const toneAfter = (...rest: Parameters<typeof events>) => rowsOf(events("run_started", "request_opened", ...rest), null)[1]?.tone;
  assert.equal(toneAfter(), "warning");
  assert.equal(toneAfter("ci_passed"), "warning");
  for (const closing of ["request_closed", "reported", "answered"] as const) assert.equal(toneAfter(closing), "plain");
  assert.equal(toneAfter(["request_opened", { ask: "Another?" }]), "plain");
  assert.equal(toneAfter(["run_started", { ...second, continues: "t-1-01", because: "user" }]), "plain");
});

test("trouble with a worker is red while it is the latest event", () => {
  for (const trouble of ["worker_failed", "worker_stopped"] as const) {
    const tones = (...rest: Parameters<typeof events>) => rowsOf(events("run_started", trouble, ...rest), null)[1]?.tone;
    assert.equal(tones(), "danger");
    assert.equal(tones("ci_passed"), "plain");
    assert.equal(tones("released"), "danger");
  }
});

test("only the latest report of a run opens its results", () => {
  const actions = rowsOf(events("run_started", "reported", "reported"), null).map(({ action }) => action?.opens);
  assert.deepEqual(actions, ["chat", undefined, "results"]);
});

test("what a run needs from the user is the last event, unless an event says it already", () => {
  const need = (text: string, cause: RunNeed["cause"] = "question", state: RunNeed["state"] = "needs you"): RunNeed => ({ text, cause, since: timeOf(30), run: "t-1-01", state });
  const asked = rowsOf(events("run_started"), need("Which one?"));
  assert.deepEqual(asked.at(-1), { key: "need", time: timeOf(30), text: "Which one?", repository: null, tone: "warning", action: CHAT });
  assert.equal(rowsOf(events("run_started"), need("Import failed", "failed", "failed")).at(-1)?.tone, "danger");
  assert.deepEqual(texts(events("run_started", "request_opened"), need("Check the import screen", "request")), ["Started", "Check the import screen"]);
  assert.deepEqual(texts(events("run_started", "worker_failed"), need("Import failed", "failed", "failed")), ["Started", "Worker failed"]);
  assert.deepEqual(texts(events("run_started", "worker_stopped"), need("Stopped without a request", "stopped")), ["Started", "Worker stopped"]);
  assert.deepEqual(texts(events("run_started", "worker_stopped"), need("Which one?")), ["Started", "Worker stopped", "Which one?"]);
  assert.deepEqual(texts(events("run_started", "worker_failed"), need("Which one?", "question", "failed")), ["Started", "Worker failed", "Which one?"]);
  assert.deepEqual(texts(events("created"), need("Which one?")), ["Which one?"]);
});

test("a closed ticket shows its latest event", () => {
  assert.equal(summaryOf(rowsOf(events("run_started", "ci_passed"), null)), "CI passed");
  assert.equal(summaryOf(rowsOf(events("created", "leased"), null)), "Not started");
});

test("with more than five events, all but the last four are folded", () => {
  const counts = (length: number) => {
    const { earlier, recent } = folded(rowsOf(events("run_started", ...Array.from({ length: length - 1 }, () => "ci_passed" as const)), null));
    return [earlier.length, recent.length];
  };
  assert.deepEqual([1, 5, 6, 9].map(counts), [[0, 1], [0, 5], [2, 4], [5, 4]]);
});

test("a row keeps its key when an earlier event is noticed later", () => {
  const [started, reported] = events("run_started", "reported");
  const [, noticed] = events("run_started", "ci_passed");
  const keysOf = (listed: Event[]) => rowsOf(listed, null).map(({ key }) => key);
  const [first, last] = keysOf([started!, reported!]);
  assert.deepEqual(keysOf([started!, noticed!, reported!]).filter((_, index) => index !== 1), [first, last]);
});

test("two events of kinds that aren't known have keys of their own", () => {
  const [started, first, next] = events("run_started", "unknown", ["unknown", { name: "cloned" }]);
  const keys = rowsOf([started!, first!, { ...next!, time: first!.time }], null).map(({ key }) => key);
  assert.equal(new Set(keys).size, 3);
});

test("a cause or an outcome that isn't known still reads as a run", () => {
  assert.deepEqual(texts(events("run_started", ["run_started", { ...second, continues: "t-1-01", because: "unknown" }])), ["Started", "Continued"]);
  assert.deepEqual(texts(events("run_started", ["run_ended", { outcome: "unknown" }])), ["Started", "Run 1 ended"]);
});

test("ready to merge is left out when nothing is left to merge", () => {
  assert.deepEqual(texts(events("run_started", "status_changed", ["status_changed", { to: "done" }])), ["Started"]);
  assert.deepEqual(texts(events("run_started", "status_changed", "run_ended", ["run_started", second])), ["Run 1 rejected", "Run 2 started"]);
});

test("ready to merge opens the PR only if there is one", () => {
  const board = { ...second, repository: "board" };
  const other = `${PR}2`;
  const actionAfter = (...steps: Parameters<typeof events>) => rowsOf(events(...steps, "status_changed"), null).at(-1)?.action;
  assert.deepEqual(actionAfter("run_started", "pr_opened", "run_ended", ["run_started", second], ["pr_opened", { ...second, pr: other }]), link(other));
  assert.equal(actionAfter("run_started", "pr_opened", ["run_started", board], ["pr_opened", { ...second, pr: other }]), null);
  const abandoned = ["run_ended", { outcome: "abandoned" }] as const;
  assert.deepEqual(actionAfter("run_started", "pr_opened", ["run_started", board], ["pr_opened", { ...second, pr: other }], [...abandoned]), link(other));
});

test("the last run to end is found whatever precision its time has", () => {
  const [first, next, early, late, followed] = events("run_started", ["run_started", { ...second, continues: "t-1-01", because: "ci" }], "run_ended", ["run_ended", second], ["run_started", third]);
  const listed = [first!, next!, { ...early!, time: "2026-12-30T10:02:00Z" }, { ...late!, time: "2026-12-30T10:02:00.5Z" }, followed!];
  assert.deepEqual(texts(listed), ["Run 2 rejected", "Run 3 started"]);
});

test("the word accepted never appears", () => {
  const everything = rowsOf(events("run_started", "pr_opened", "reported", "ci_passed", "status_changed"), null);
  assert.doesNotMatch(JSON.stringify(everything), /accepted/i);
});
