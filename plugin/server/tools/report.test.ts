import assert from "node:assert/strict";
import { test } from "node:test";
import { report } from "./report.ts";
import { MAX_INPUT_LENGTH } from "./checked-tool.ts";
import { problems } from "./testing.ts";

const change = report({ kind: "change", criteria: ["c1", "c3"] });
const probe = report({ kind: "probe", criteria: ["c1"] });

const MET = { id: "c1", met: true, evidence: "A test" };
const UNMET = { id: "c3", met: false, reason: "No time" };
const CHANGE = {
  outcome: "completed",
  pr: "https://github.com/a/b/pull/1",
  summary: "Done",
  criteria: [MET, UNMET],
  decisions: ["Kept it small"],
  follow_ups: [{ title: "Icons", why_not_now: "They need a designer" }],
};
const PROBE = { outcome: "answered", answer: "Yes", evidence: "I ran it", recommendation: "Build it" };

test("a complete report is accepted", async () => {
  assert.deepEqual(await problems(change, CHANGE), []);
  assert.deepEqual(await problems(change, { ...CHANGE, criteria: [UNMET, MET], decisions: [], follow_ups: [] }), []);
  assert.deepEqual(await problems(probe, PROBE), []);
  assert.deepEqual(await problems(probe, { ...PROBE, outcome: "failed" }), []);
  assert.deepEqual(await problems(report({ kind: "change", criteria: [] }), { ...CHANGE, criteria: [] }), []);
});

test("every field is required and none may be blank", async () => {
  for (const [tool, complete] of [[change, CHANGE], [probe, PROBE]] as const) {
    const fields = Object.keys(complete);
    const missing = await problems(tool, {});
    assert.deepEqual(missing.map((problem) => problem.split(":")[0]), fields);
    for (const [field, value] of Object.entries(complete)) {
      if (typeof value !== "string" || field === "outcome" || field === "pr") continue;
      assert.deepEqual(await problems(tool, { ...complete, [field]: " " }), [`${field}: must not be blank`]);
    }
  }
});

test("only a completed change needs a pull request", async () => {
  assert.deepEqual(await problems(change, { ...CHANGE, pr: null }), ['pr: must not be null when the outcome is "completed"']);
  for (const outcome of ["rejected", "failed"]) {
    assert.deepEqual(await problems(change, { ...CHANGE, outcome, pr: null }), []);
  }
});

test("a met criterion has evidence and an unmet one a reason", async () => {
  const found = await problems(change, { ...CHANGE, criteria: [{ id: "c1", met: true, reason: "x" }, { id: "c3", met: false, evidence: "x" }] });
  assert.deepEqual(found, [
    "criteria[0].evidence: is missing, and the criterion is met",
    "criteria[0].reason: must be left out, because the criterion is met",
    "criteria[1].reason: is missing, and the criterion is not met",
    "criteria[1].evidence: must be left out, because the criterion is not met",
  ]);
});

test("a criterion that says neither met nor unmet still needs evidence or a reason", async () => {
  const about = async (entry: object) => (await problems(change, { ...CHANGE, criteria: [{ id: "c1", ...entry }, UNMET] })).map((problem) => problem.split(":")[0]);
  assert.deepEqual(await about({}), ["criteria[0].met", "criteria[0]"]);
  assert.deepEqual(await about({ evidence: "x", reason: "x" }), ["criteria[0].met", "criteria[0]"]);
  assert.deepEqual(await about({ evidence: "x" }), ["criteria[0].met"]);
});

test("a report that Paseo's chat would cut is refused", async () => {
  const rest = JSON.stringify({ ...PROBE, evidence: "" }).length;
  const evidence = "x".repeat(MAX_INPUT_LENGTH - rest);
  assert.deepEqual(await problems(probe, { ...PROBE, evidence }), []);
  assert.match((await problems(probe, { ...PROBE, evidence: `${evidence}x` })).join(), /^the input has 32001 characters/);
});

test("the criteria are exactly those of the run", async () => {
  assert.deepEqual(await problems(change, { ...CHANGE, criteria: [MET, MET, { ...UNMET, id: "c2" }] }), [
    "criteria: c3 is missing",
    'criteria: "c2" is not a criterion of this run',
    'criteria: "c1" is there more than once',
  ]);
});

test("a refused report names every problem, of whatever kind", async () => {
  const found = await problems(change, {
    outcome: "completed",
    pr: null,
    summary: "",
    criteria: [{ id: "c1", met: true, evidence: " " }, { id: "c9", met: "yes" }],
    decisions: "none",
    follow_ups: [{ title: "Icons" }],
    run: "t-7k2m-01",
  });
  assert.deepEqual(found.map((problem) => problem.split(": ")[0]), [
    "summary",
    "criteria[0].evidence",
    "criteria[1].met",
    "decisions",
    "follow_ups[0].why_not_now",
    "Unrecognized key",
    "pr",
    "criteria[1]",
    "criteria",
    "criteria",
  ]);
});
