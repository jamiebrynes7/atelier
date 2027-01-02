import assert from "node:assert/strict";
import { test } from "node:test";
import { blockerOf } from "./blockers.ts";
import type { BacklogTicket } from "./groups.ts";
import { ticket } from "./testing.ts";

const OPEN: BacklogTicket = { ...ticket("t-1"), state: "ready" };

test("an open blocker is a link once the list has it", () => {
  assert.deepEqual(blockerOf("t-1", { openBlockers: ["t-1"], tickets: [OPEN] }), { kind: "open", ticket: OPEN });
});

test("an open blocker can't be read only if a list was read without it", () => {
  const openBlockers = ["t-2"];
  assert.equal(blockerOf("t-2", { openBlockers, tickets: [OPEN] }).kind, "unreadable");
  assert.equal(blockerOf("t-2", { openBlockers, tickets: null }).kind, "unknown");
});

test("a blocker that doesn't block any more is closed, also before the list is read", () => {
  for (const tickets of [[OPEN], null]) assert.equal(blockerOf("t-3", { openBlockers: ["t-1"], tickets }).kind, "closed");
});
