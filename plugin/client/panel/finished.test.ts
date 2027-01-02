import assert from "node:assert/strict";
import { test } from "node:test";
import type { Finished } from "../../shared/finished.ts";
import { finishedIn } from "./finished.ts";

const ticket = (id: string, closed_at: string, status: "done" | "scrapped" = "done") => ({ id, title: `Ticket ${id}`, status, closed_at });
const read = (tickets: Finished["tickets"], unreadable: Finished["unreadable"] = []) => ({ value: { tickets, unreadable }, error: null });
const ids = ({ tickets }: ReturnType<typeof finishedIn>) => tickets.map(({ id }) => id);

test("tickets finished in several studios are one list, the last one closed first", () => {
  const found = finishedIn(
    [
      { directory: "/work", answer: read([ticket("t-3", "2026-12-30T12:00:00Z"), ticket("t-1", "2026-12-28T12:00:00Z")]) },
      { directory: "/home", answer: read([ticket("t-2", "2026-12-29T12:00:00Z", "scrapped")]) },
    ],
    [],
    null,
  );
  assert.deepEqual(ids(found), ["t-3", "t-2", "t-1"]);
  assert.deepEqual(found.tickets[1], { directory: "/home", id: "t-2", title: "Ticket t-2", closedAt: "2026-12-29T12:00:00Z", isScrapped: true });
  assert.deepEqual(found.problems, []);
});

test("a ticket that is in flight again isn't listed twice", () => {
  const answer = read([ticket("t-1", "2026-12-28T12:00:00Z")]);
  const inFlight = [{ directory: "/work", id: "t-1", title: "Ticket t-1" }];
  assert.deepEqual(ids(finishedIn([{ directory: "/work", answer }], inFlight, null)), []);
  assert.deepEqual(ids(finishedIn([{ directory: "/home", answer }], inFlight, null)), ["t-1"]);
});

test("what can't be read is named beside the rest, also when nothing else is there", () => {
  const unreadable = [{ path: "archive/inbox/t-2/ticket.md", reason: "it can't be read" }];
  const problems = ["archive/inbox/t-2/ticket.md: it can't be read"];
  const beside = finishedIn([{ directory: "/work", answer: read([ticket("t-1", "2026-12-28T12:00:00Z")], unreadable) }], [], null);
  assert.deepEqual([ids(beside), beside.problems], [["t-1"], problems]);
  assert.deepEqual(finishedIn([{ directory: "/work", answer: read([], unreadable) }], [], null), { tickets: [], problems });
});

test("a command that fails keeps what it showed, with an error that isn't shown above already", () => {
  const answer = { ...read([ticket("t-1", "2026-12-28T12:00:00Z")]), error: "broken" };
  const studios = [{ directory: "/work", answer }, { directory: "/home", answer: { value: null, error: "broken" } }, { directory: "/new", answer: undefined }];
  const found = finishedIn(studios, [], null);
  assert.deepEqual([ids(found), found.problems], [["t-1"], ["broken"]]);
  assert.deepEqual(finishedIn(studios, [], "broken").problems, []);
});
