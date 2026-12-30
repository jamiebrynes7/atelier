import assert from "node:assert/strict";
import { test } from "node:test";
import { OTHER_AGENTS, sections, toggled } from "./sections.ts";

test("every section starts collapsed, and each is toggled by itself", () => {
  const { expanded } = sections.schema.parse({});
  assert.deepEqual(expanded, []);
  const one = toggled(expanded, OTHER_AGENTS);
  assert.deepEqual(one, [OTHER_AGENTS]);
  assert.deepEqual(toggled(toggled(one, "another"), OTHER_AGENTS), ["another"]);
});
