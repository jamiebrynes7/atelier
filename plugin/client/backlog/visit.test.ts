import assert from "node:assert/strict";
import { test } from "node:test";
import { Visit } from "./visit.ts";

test("a search and the place in the list last until the last copy of the screen is gone", () => {
  const visit = new Visit();
  const leaveList = visit.enter();
  visit.searchFor("order");
  visit.scrolledTo = 120;
  const leaveTicket = visit.enter();
  assert.deepEqual([visit.current(), visit.scrolledTo], [{ search: "order", copies: 2 }, 120]);
  leaveTicket();
  assert.deepEqual([visit.current(), visit.scrolledTo], [{ search: "order", copies: 1 }, 120]);
  leaveList();
  assert.deepEqual([visit.current(), visit.scrolledTo], [{ search: "", copies: 0 }, 0]);
});

test("the next copy opens at a group once, without the search that could hide it", () => {
  const visit = new Visit();
  visit.enter();
  visit.searchFor("order");
  visit.openNextAt("/work inbox");
  assert.deepEqual([visit.startAt, visit.current().search], ["/work inbox", ""]);
  visit.enter();
  assert.equal(visit.startAt, null);
});

test("the copies of the screen hear of each search until they leave, and not of scrolling", () => {
  const visit = new Visit();
  const heard: string[] = [];
  const stop = visit.subscribe(() => heard.push(visit.current().search));
  visit.searchFor("a");
  visit.scrolledTo = 40;
  stop();
  visit.searchFor("ab");
  assert.deepEqual(heard, ["a"]);
});
