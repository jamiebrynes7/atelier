import assert from "node:assert/strict";
import { test } from "node:test";
import { type Inbox, inboxesToShow } from "./inboxes.ts";

const counted = (name: string, count: number): Inbox => ({ studio: { directory: `/${name}`, name }, drafts: { status: "counted", count } });
const failed = (name: string, error: string): Inbox => ({ studio: { directory: `/${name}`, name }, drafts: { status: "failed", error } });

test("one studio has no heading, and its error is at the top", () => {
  assert.deepEqual(inboxesToShow([counted("a", 4)], null), {
    error: null,
    studios: [{ key: "/a", heading: null, error: null, drafts: 4 }],
  });
  assert.deepEqual(inboxesToShow([failed("a", "broken")], null), {
    error: "broken",
    studios: [{ key: "/a", heading: null, error: null, drafts: null }],
  });
});

test("of two studios, only the one that failed shows an error", () => {
  assert.deepEqual(inboxesToShow([counted("a", 0), failed("b", "broken")], null), {
    error: null,
    studios: [
      { key: "/a", heading: "a", error: null, drafts: 0 },
      { key: "/b", heading: "b", error: "broken", drafts: null },
    ],
  });
});

test("an error that every studio has is shown once, at the top", () => {
  const same = inboxesToShow([failed("a", "no CLI"), failed("b", "no CLI")], null);
  assert.equal(same.error, "no CLI");
  assert.deepEqual(same.studios.map(({ error }) => error), [null, null]);
  const different = inboxesToShow([failed("a", "one"), failed("b", "two")], null);
  assert.equal(different.error, null);
  assert.deepEqual(different.studios.map(({ error }) => error), ["one", "two"]);
});

test("a host that can't be reached keeps its studios and loses their counts", () => {
  assert.deepEqual(inboxesToShow([counted("a", 4), failed("b", "broken")], "offline"), {
    error: "offline",
    studios: [
      { key: "/a", heading: "a", error: null, drafts: null },
      { key: "/b", heading: "b", error: null, drafts: null },
    ],
  });
  assert.deepEqual(inboxesToShow([], "offline"), { error: "offline", studios: [] });
});

test("a studio that is still being counted is shown without a number", () => {
  const { error, studios } = inboxesToShow([counted("a", 4), { studio: { directory: "/b", name: "b" }, drafts: undefined }], null);
  assert.equal(error, null);
  assert.deepEqual(studios.map(({ heading, drafts }) => [heading, drafts]), [["a", 4], ["b", null]]);
});

test("a host without studios shows neither an inbox nor an error", () => {
  assert.deepEqual(inboxesToShow([], null), { error: null, studios: [] });
});
