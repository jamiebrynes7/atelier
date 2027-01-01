import assert from "node:assert/strict";
import { test, type TestContext } from "node:test";
import type { Outcome } from "../../shared/capture.ts";
import { explanationOf, IdeaPill, labelOf, LOOK_IN_THE_INBOX, SHOWN_FOR_MS } from "./pill.ts";

const ticket = { id: "t-1", title: "Retry uploads", kind: "bug", body: "Retry." };
const FILED: Outcome[] = [
  { status: "written up", ticket },
  { status: "as typed", ticket, reason: "no credit" },
];
const NOT_FILED: Outcome = { status: "not filed", reason: "no studio", mayBeFiled: false };

function shownPill(t: TestContext) {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  t.after(() => t.mock.timers.reset());
  const shown = { labels: [] as string[], removals: 0 };
  const pill = new IdeaPill("retry uploads", () => ({
    update: (progress) => shown.labels.push(labelOf(progress)),
    remove: () => shown.removals++,
  }));
  return { pill, shown };
}

for (const outcome of FILED) {
  test(`the pill of an idea ${outcome.status} goes away after a while`, (t) => {
    const { pill, shown } = shownPill(t);
    assert.equal(labelOf(pill.current()), "Writing up your idea…");
    pill.settle(outcome);
    assert.deepEqual(shown.labels, [outcome.status === "as typed" ? "Idea filed as typed" : ticket.title]);
    t.mock.timers.tick(SHOWN_FOR_MS - 1);
    assert.equal(shown.removals, 0);
    t.mock.timers.tick(1);
    assert.equal(shown.removals, 1);
  });
}

test("the pill stays as long as its popover is open", (t) => {
  const { pill, shown } = shownPill(t);
  pill.settle(FILED[0]!);
  pill.popoverOpened()();
  assert.equal(shown.removals, 0);
  const close = pill.popoverOpened();
  t.mock.timers.tick(SHOWN_FOR_MS);
  assert.equal(shown.removals, 0);
  close();
  assert.equal(shown.removals, 1);
});

test("the pill of an idea that isn't filed stays until it is dismissed", (t) => {
  const { pill, shown } = shownPill(t);
  pill.settle(NOT_FILED);
  assert.deepEqual(shown.labels, ["Idea not filed"]);
  t.mock.timers.tick(SHOWN_FOR_MS * 100);
  pill.popoverOpened()();
  assert.equal(shown.removals, 0);
  pill.dismiss();
  assert.equal(shown.removals, 1);
});

test("the first outcome counts, and an open popover is told of it", (t) => {
  const { pill, shown } = shownPill(t);
  let told = 0;
  pill.subscribe(() => told++);
  pill.settle(FILED[0]!);
  pill.settle(NOT_FILED);
  assert.equal(pill.current(), FILED[0]);
  assert.deepEqual([told, shown.labels], [1, [ticket.title]]);
});

test("the popover explains what went wrong, and sends the user to the inbox only if the idea may be there", () => {
  const explained = (reason: string, mayBeFiled: boolean) => explanationOf({ status: "not filed", reason, mayBeFiled });
  assert.equal(explanationOf(FILED[0]!), null);
  assert.equal(explanationOf(FILED[1]!), "Filed as typed. no credit.");
  assert.equal(explained("atelier: no space", false), "atelier: no space");
  assert.equal(explained("It took too long", true), `It took too long. ${LOOK_IN_THE_INBOX}`);
  assert.equal(explained("It took too long.", true), `It took too long. ${LOOK_IN_THE_INBOX}`);
});
