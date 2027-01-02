import assert from "node:assert/strict";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { run } from "../../shared/history.ts";
import { resultsOf } from "./results.ts";

const [change, probe, unreported] = contract.shown_runs.map((shown) => resultsOf(run.parse(shown)));

test("results list unmet criteria with their reason, then met ones, then follow-ups", () => {
  assert.deepEqual(change, {
    of: "change",
    criteria: [
      { key: "c2", tone: "unmet", text: "The summary is readable", detail: "Too long on a phone" },
      { key: "c1", tone: "met", text: "Epics become workstreams", detail: "A test" },
    ],
    met: 1,
    followUps: [
      { key: "follow-up-0", tone: "follow-up", text: "Icons", detail: "They need a designer" },
    ],
  });
});

test("a probe has its answer, recommendation and evidence", () => {
  assert.deepEqual(probe, {
    of: "probe",
    passages: [
      { heading: "Answer", text: "Yes" },
      { heading: "Recommendation", text: "Build it" },
      { heading: "Evidence", text: "I ran it" },
    ],
  });
});

test("a run without a report has no results", () => {
  assert.deepEqual(unreported, { of: "nothing" });
});

test("a criterion whose text isn't known goes by its id", () => {
  const { report } = run.parse(contract.shown_runs[0]);
  const results = resultsOf({ criteria: [], report });
  assert.deepEqual(results.of === "change" && results.criteria.map(({ text }) => text), ["c2", "c1"]);
});
