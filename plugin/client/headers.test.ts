import assert from "node:assert/strict";
import { test } from "node:test";
import { type Asked, errorAt, studiosToShow } from "./headers.ts";

const counted = (name: string, inbox_drafts: number): Asked => ({
  studio: { directory: `/${name}`, name },
  answer: { value: { workstreams: [], leases: [], runs: [], inbox_drafts }, error: null },
});
const failed = (name: string, error: string): Asked => ({ studio: { directory: `/${name}`, name }, answer: { value: null, error } });

function shown(asked: Asked[], unreachable: string | null) {
  const { error, studios } = studiosToShow(asked, unreachable);
  const rows = studios.map(({ studio, heading, error, overview }) => ({ key: studio.directory, heading, error, drafts: overview && overview.inbox_drafts }));
  return { error, studios: rows };
}

test("one studio has no heading, and its error is at the top", () => {
  assert.deepEqual(shown([counted("a", 4)], null), {
    error: null,
    studios: [{ key: "/a", heading: null, error: null, drafts: 4 }],
  });
  assert.deepEqual(shown([failed("a", "broken")], null), {
    error: "broken",
    studios: [{ key: "/a", heading: null, error: null, drafts: null }],
  });
});

test("of two studios, only the one that failed shows an error", () => {
  assert.deepEqual(shown([counted("a", 0), failed("b", "broken")], null), {
    error: null,
    studios: [
      { key: "/a", heading: "a", error: null, drafts: 0 },
      { key: "/b", heading: "b", error: "broken", drafts: null },
    ],
  });
});

test("an error that every studio has is shown once, at the top", () => {
  const same = shown([failed("a", "no CLI"), failed("b", "no CLI")], null);
  assert.equal(same.error, "no CLI");
  assert.deepEqual(same.studios.map(({ error }) => error), [null, null]);
  const different = shown([failed("a", "one"), failed("b", "two")], null);
  assert.equal(different.error, null);
  assert.deepEqual(different.studios.map(({ error }) => error), ["one", "two"]);
});

test("a host that can't be reached keeps its studios and loses their counts", () => {
  assert.deepEqual(shown([counted("a", 4), failed("b", "broken")], "offline"), {
    error: "offline",
    studios: [
      { key: "/a", heading: "a", error: null, drafts: null },
      { key: "/b", heading: "b", error: null, drafts: null },
    ],
  });
  assert.deepEqual(shown([], "offline"), { error: "offline", studios: [] });
});

test("a studio that is still being counted is shown without a number", () => {
  const { error, studios } = shown([counted("a", 4), { studio: { directory: "/b", name: "b" }, answer: undefined }], null);
  assert.equal(error, null);
  assert.deepEqual(studios.map(({ heading, drafts }) => [heading, drafts]), [["a", 4], ["b", null]]);
});

test("a studio is pending until it has answered or the host can't be reached", () => {
  const asked = [counted("a", 4), failed("b", "broken"), { studio: { directory: "/c", name: "c" }, answer: undefined }];
  const pending = (unreachable: string | null) => studiosToShow(asked, unreachable).studios.map(({ isPending }) => isPending);
  assert.deepEqual(pending(null), [false, false, true]);
  assert.deepEqual(pending("offline"), [false, false, false]);
});

test("a studio that fails or can't be reached still has what it answered last", () => {
  const { answer } = counted("a", 4);
  const broken: Asked = { studio: { directory: "/a", name: "a" }, answer: { ...answer!, error: "broken" } };
  for (const { studios } of [studiosToShow([broken], null), studiosToShow([broken], "offline")]) {
    assert.deepEqual(studios.map(({ overview, lastOverview }) => [overview, lastOverview]), [[null, answer!.value]]);
  }
});

test("a host without studios shows neither an inbox nor an error", () => {
  assert.deepEqual(shown([], null), { error: null, studios: [] });
});

test("the error at a studio is the one that all have, or else its own", () => {
  const some = studiosToShow([counted("a", 0), failed("b", "broken")], null);
  assert.deepEqual(["/a", "/b", "/gone"].map((directory) => errorAt(some, directory)), [null, "broken", null]);
  const all = studiosToShow([failed("a", "no CLI"), failed("b", "no CLI")], null);
  assert.deepEqual(["/a", "/b"].map((directory) => errorAt(all, directory)), ["no CLI", "no CLI"]);
});
