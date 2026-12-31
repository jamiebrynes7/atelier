import assert from "node:assert/strict";
import { test } from "node:test";
import { afterClick, openIn, openTickets, panelAdded, REMEMBERED, withWorkspace } from "./panel.ts";

test("one ticket is open per thread, and a second click closes it", () => {
  const { tickets } = openTickets.schema.parse({});
  const both = afterClick(afterClick(tickets, "a", "t-1"), "b", "t-2");
  assert.deepEqual([openIn(both, "a"), openIn(both, "b"), openIn(both, "c")], ["t-1", "t-2", null]);
  assert.equal(openIn(afterClick(both, "a", "t-3"), "a"), "t-3");
  const closed = afterClick(both, "a", "t-1");
  assert.deepEqual([openIn(closed, "a"), openIn(closed, "b")], [null, "t-2"]);
});

test("the newest threads and workspaces are remembered", () => {
  const ids = Array.from({ length: REMEMBERED + 1 }, (_, index) => `id-${index}`);
  const tickets = ids.reduce((open, id) => afterClick(open, id, "t-1"), openTickets.schema.parse({}).tickets);
  const workspaces = ids.reduce(withWorkspace, panelAdded.schema.parse({}).workspaces);
  assert.deepEqual(tickets.map(({ thread }) => thread), ids.slice(1));
  assert.deepEqual(workspaces, ids.slice(1));
  assert.equal(withWorkspace(workspaces, ids[1]!).at(-1), ids[1]);
});
