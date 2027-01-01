import assert from "node:assert/strict";
import { test } from "node:test";
import { bodyWithOriginal, draftAsTyped, MAX_TITLE_LENGTH } from "./ticket.ts";

test("the original text ends the description, with its line breaks as Markdown breaks", () => {
  const body = (text: string) => bodyWithOriginal("Retry.\n", text);
  assert.equal(body("retry uploads"), "Retry.\n\n*As captured:* retry uploads");
  assert.equal(body("retry uploads\r\ntwice"), "Retry.\n\n*As captured:*\n\nretry uploads  \ntwice");
  assert.equal(body("uploads:\n- retry\n\nsoon"), "Retry.\n\n*As captured:*\n\nuploads:  \n- retry\n\nsoon");
});

test("an idea filed as typed has all of its text, and its start as title", () => {
  assert.deepEqual(draftAsTyped("\n  retry\tuploads \nsoon"), {
    title: "retry uploads",
    body: "\n  retry\tuploads  \nsoon",
    kind: "idea",
    repositories: [],
  });
});

test("a long title is cut at a word, and never within a character", () => {
  const titleOf = (text: string) => draftAsTyped(text).title;
  const fits = "a".repeat(MAX_TITLE_LENGTH);
  assert.equal(titleOf(fits), fits);
  assert.equal(titleOf(`${"word ".repeat(15)}unfinished`), `${"word ".repeat(15).trim()}…`);
  assert.equal(titleOf(`${fits}a`), `${"a".repeat(MAX_TITLE_LENGTH - 1)}…`);
  assert.equal(titleOf("🎨".repeat(MAX_TITLE_LENGTH + 1)), `${"🎨".repeat(MAX_TITLE_LENGTH - 1)}…`);
});
