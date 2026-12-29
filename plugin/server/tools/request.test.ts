import assert from "node:assert/strict";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { request, requestDone } from "./request.ts";
import { call, problems, untested } from "./testing.ts";

const REVIEW = { kind: "review", ask: "Review the change", link: "obelus://session/ob-4k2m9x" };

test("an accepted call is answered with its time, in UTC", async () => {
  for (const [tool, input] of [[request, REVIEW], [requestDone, {}]] as const) {
    const before = Date.now();
    const { isError, text } = await call(tool, input);
    const time = text.slice(contract.accepted.length);
    assert.equal(isError, false);
    assert.ok(text.startsWith(contract.accepted), text);
    assert.match(time, /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/);
    assert.ok(Date.parse(time) >= before && Date.parse(time) <= Date.now(), text);
  }
});

test("a request that the CLI reads is accepted", async () => {
  for (const input of contract.requests) assert.deepEqual(await problems(request, input), []);
});

test("the CLI is tested with every field and value of a request", () => {
  assert.deepEqual(untested(request, contract.requests), []);
});

test("only what is answered in the chat needs no link", async () => {
  for (const kind of ["review", "ui_check"]) {
    assert.deepEqual(await problems(request, { ...REVIEW, kind }), []);
    assert.deepEqual(await problems(request, { kind, ask: "Look" }), [`link: a ${kind} needs the address where the user answers`]);
  }
  for (const kind of ["decision", "question"]) {
    assert.deepEqual(await problems(request, { kind, ask: "Which one?" }), []);
    assert.deepEqual(await problems(request, { kind, ask: "Which one?", link: "https://example.com/1" }), []);
  }
});

test("an ask is one line of 1 to 80 characters, as it is in the chat", async () => {
  assert.deepEqual(await problems(request, { ...REVIEW, ask: "x".repeat(80) }), []);
  assert.match((await problems(request, { ...REVIEW, ask: "x".repeat(81) })).join(), /^ask: .*80/);
  assert.match((await problems(request, { ...REVIEW, ask: " ".repeat(20) + "x".repeat(75) })).join(), /^ask: .*80/);
  assert.deepEqual(await problems(request, { ...REVIEW, ask: " " }), ["ask: must not be blank"]);
  assert.deepEqual(await problems(request, { ...REVIEW, ask: "a\nb" }), ["ask: must be a single line"]);
});

test("a refused request names every problem", async () => {
  const found = await problems(request, { kind: "review", ask: "", why: "because" });
  assert.deepEqual(found, ["ask: must not be blank", 'Unrecognized key: "why"', "link: a review needs the address where the user answers"]);
  const wrong = await problems(request, { kind: "chat", ask: 5, link: "over there" });
  assert.deepEqual(wrong.map((problem) => problem.split(":")[0]), ["kind", "ask", "link"]);
});
