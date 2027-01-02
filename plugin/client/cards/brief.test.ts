import assert from "node:assert/strict";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { briefIn } from "./brief.ts";

const [change] = contract.briefs;

test("a brief of each kind is recognised and kept whole", () => {
  for (const { start } of contract.briefs) {
    const text = `${start}This brief holds everything.\n\n## Task\n\n# Another heading\n`;
    assert.deepEqual(briefIn({ text }), { text });
  }
});

test("a message that isn't a brief stays as it is", () => {
  const { start } = change!;
  const others = ["", "Hello", "# Show stale PRs", "# Show stale PRs\n\nPlease do this.", `Look at this:\n\n${start}`, start.replace(/^# .*\n\n/, ""), start.replace("\n\n", "\n")];
  for (const text of others) assert.equal(briefIn({ text }), null, text);
});

test("a message with images stays as it is, because a brief has none", () => {
  const { start: text } = change!;
  const image = {} as NonNullable<Parameters<typeof briefIn>[0]["images"]>[number];
  assert.equal(briefIn({ text, images: [image] }), null);
  assert.deepEqual(briefIn({ text, images: [] }), { text });
});
