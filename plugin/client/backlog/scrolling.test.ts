import assert from "node:assert/strict";
import { test } from "node:test";
import { Scrolling, type ScrollStart } from "./scrolling.ts";

function scrollingFrom(start: Partial<ScrollStart>) {
  const scrolled: number[] = [];
  return { scrolling: new Scrolling({ offset: 0, group: null, ...start }, (offset) => scrolled.push(offset)), scrolled };
}

test("a list goes back to where it was each time it grows", () => {
  const { scrolling, scrolled } = scrollingFrom({ offset: 120 });
  scrolling.grew();
  scrolling.grew();
  scrolling.placedGroup("/work inbox", 40);
  assert.deepEqual(scrolled, [120, 120]);
});

test("a list that opens at a group follows only that group", () => {
  const { scrolling, scrolled } = scrollingFrom({ offset: 120, group: "b" });
  scrolling.grew();
  scrolling.placedGroup("a", 40);
  scrolling.placedGroup("b", 300);
  scrolling.placedGroup("b", 700);
  assert.deepEqual(scrolled, [300, 700]);
});

test("nothing moves the list any more once the user scrolls it or it has settled", () => {
  const { scrolling, scrolled } = scrollingFrom({ group: "b" });
  scrolling.stopPlacing();
  scrolling.placedGroup("b", 300);
  assert.deepEqual(scrolled, []);
});

test("a list that was never scrolled is where it started", () => {
  assert.equal(scrollingFrom({ offset: 120 }).scrolling.offset, 120);
});
