import assert from "node:assert/strict";
import { test } from "node:test";
import type { ListedTicket } from "../../shared/backlog.ts";
import { run } from "../testing.ts";
import { stateOf } from "./standing.ts";
import { backlogWith, ticket } from "./testing.ts";

const held = { thread: "thread", state: "held" } as const;
const { overview } = backlogWith({});
const state = (changes: Partial<ListedTicket>) => stateOf(ticket("t-1", changes), overview);

test("a ticket's state is the first that fits", () => {
  const running = { ...overview, runs: [run("t-1", "thread")] };
  const everything = ticket("t-1", { status: "draft", lease: held, open_blockers: ["t-2"] });
  assert.equal(stateOf(everything, running), "running");
  assert.equal(stateOf(everything, overview), "held");
  assert.equal(state({ status: "draft", open_blockers: ["t-2"] }), "blocked");
  assert.equal(state({ open_blockers: ["t-2"] }), "blocked");
  assert.equal(state({ status: "draft" }), "draft");
  assert.equal(state({}), "ready");
});

test("a ticket that was accepted and waits for its merge is running", () => {
  assert.equal(state({ status: "accepted" }), "running");
  const accepted = { ...overview, runs: [run("t-1", "thread", null, { stage: "accepted" })] };
  assert.equal(stateOf(ticket("t-1", { status: "accepted", lease: held }), accepted), "running");
});

test("a lease counts unless its thread is gone", () => {
  assert.equal(state({ lease: { ...held, state: "unknown" } }), "held");
  assert.equal(state({ lease: { ...held, state: "dropped" } }), "ready");
});
