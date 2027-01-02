import assert from "node:assert/strict";
import { test } from "node:test";
import type { PluginScreenParams } from "@getpaseo/plugin/client";
import { isSame, type Opened, openedIn, paramsFor } from "./place.ts";

const TICKET: Opened = { directory: "/work", kind: "ticket", id: "t-1" };
const ABOUT: Opened = { directory: "/work", kind: "workstream", id: "w-1" };

test("what is open survives the trip through the screen's address", () => {
  for (const opened of [TICKET, ABOUT]) assert.deepEqual(openedIn(paramsFor(opened)), opened);
});

test("an address that names no ticket opens the list", () => {
  const incomplete: PluginScreenParams[] = [{}, { studio: "/work" }, { ticket: "t-1" }];
  for (const params of incomplete) assert.equal(openedIn(params), null);
});

test("only the row of what is open is marked", () => {
  assert.ok(isSame(TICKET, { ...TICKET }));
  assert.ok(!isSame(TICKET, { ...TICKET, directory: "/private" }));
  assert.ok(!isSame(TICKET, { ...ABOUT, id: "t-1" }));
  assert.ok(!isSame(null, TICKET));
});
