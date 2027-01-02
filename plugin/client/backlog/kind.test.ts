import assert from "node:assert/strict";
import { test } from "node:test";
import contract from "../../contract.json" with { type: "json" };
import { lookOfKind } from "./kind.ts";

const { kinds } = contract.capture.kinds;

test("a kind has the icon that the CLI names, as Paseo spells it", () => {
  const icons = kinds.map(({ name }) => [name, lookOfKind(kinds, name).icon]);
  assert.deepEqual(Object.fromEntries(icons), {
    feature: "Sparkles",
    bug: "Bug",
    refactor: "Shuffle",
    chore: "Brush",
    probe: "Microscope",
    idea: "Lightbulb",
    rollout: "FlaskConical",
  });
  assert.equal(lookOfKind([{ name: "a", icon: "arrow-down-0-1", color: "gray" }], "a").icon, "ArrowDown01");
});

test("every color that the CLI names but gray has a value of its own", () => {
  const colors = contract.backlog.colors.map((color) => [color, lookOfKind([{ name: "a", icon: "tag", color }], "a").color] as const);
  assert.deepEqual(colors.filter(([, value]) => value === null).map(([color]) => color), ["gray"]);
  assert.equal(new Set(colors.map(([, value]) => value)).size, colors.length);
});

test("a kind that the CLI doesn't list gets a gray tag", () => {
  assert.deepEqual(lookOfKind(kinds, "broken"), { icon: "Tag", color: null });
});
