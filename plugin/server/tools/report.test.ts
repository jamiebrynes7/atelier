import assert from "node:assert/strict";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { change as shownChange } from "../../shared/report.ts";
import { report } from "./report.ts";
import { MAX_INPUT_LENGTH } from "./checked-tool.ts";
import { problems, untested } from "./testing.ts";
import type { Worker } from "./worker.ts";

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

test("a report that the CLI reads is accepted", async () => {
  for (const { kind, criteria, input } of contract.reports) {
    assert.deepEqual(await problems(report({ kind: kind as Worker["kind"], criteria }), input), []);
  }
});

test("the CLI is tested with every field and value of a report", () => {
  for (const [kind, tool] of [["change", change], ["probe", probe]] as const) {
    const samples = contract.reports.filter((sample) => sample.kind === kind);
    assert.deepEqual(untested(tool, samples.map(({ input }) => input)), []);
  }
});

test("the criteria may come in any order", async () => {
  assert.deepEqual(await problems(change, { ...CHANGE, criteria: [UNMET, MET] }), []);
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

test("every field of a criterion and a follow-up is required", async () => {
  const missing = await problems(change, { ...CHANGE, criteria: [MET, UNMET, {}], follow_ups: [{}] });
  assert.deepEqual(missing.map((problem) => problem.split(":")[0]), [
    "criteria[2].id",
    "criteria[2].met",
    "follow_ups[0].title",
    "follow_ups[0].why_not_now",
    "criteria[2]",
  ]);
});

test("only a completed change needs a pull request", async () => {
  assert.deepEqual(await problems(change, { ...CHANGE, pr: null }), ['pr: must not be null when the outcome is "completed"']);
  for (const outcome of ["rejected", "failed"]) {
    assert.deepEqual(await problems(change, { ...CHANGE, outcome, pr: null }), []);
  }
});

test("the tool and the card in the chat take the same addresses of pull requests", async () => {
  const taken = [CHANGE.pr, ` ${CHANGE.pr}`, `${CHANGE.pr}\n`, "HTTP://example.com/1"];
  const refused = ["", "1", "ftp://example.com/1", "javascript:alert(1)", "https:example.com/1"];
  for (const pr of [...taken, ...refused]) {
    const isTaken = taken.includes(pr);
    assert.equal((await problems(change, { ...CHANGE, pr })).length === 0, isTaken, pr);
    assert.equal(shownChange.safeParse({ ...CHANGE, pr }).success, isTaken, pr);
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
