import assert from "node:assert/strict";
import { test } from "node:test";
import type { Overview } from "./studios.ts";
import { lastTitles, remembering, type SavedTitles, TICKETS_REMEMBERED } from "./titles.ts";

const NOTHING: SavedTitles = lastTitles.schema.parse({});

function read(workstream: string, tickets: string[], directory = "/work") {
  const leases = tickets.map((id) => ({ thread: "a", ticket: { id, title: `Title of ${id}` }, workstream: null }));
  const overview: Overview = { workstreams: [{ id: "w-a", title: workstream }], leases, runs: [], inbox_drafts: 0 };
  return { directory, overview };
}

test("titles are written only when one is new or has changed", () => {
  const first = remembering(NOTHING, [read("Importer", ["t-a", "t-b"])])!;
  assert.deepEqual(first.studios["/work"], { workstreams: { "w-a": "Importer" }, tickets: { "t-a": "Title of t-a", "t-b": "Title of t-b" } });
  assert.equal(remembering(first, [read("Importer", ["t-b"])]), null);
  assert.equal(remembering(first, []), null);
  const renamed = remembering(first, [read("Import", ["t-c"])])!;
  assert.equal(renamed.studios["/work"]!.workstreams["w-a"], "Import");
  assert.deepEqual(Object.keys(renamed.studios["/work"]!.tickets), ["t-a", "t-b", "t-c"]);
});

test("each studio has its own titles", () => {
  const both = remembering(NOTHING, [read("Importer", []), read("Garden", [], "/home")])!;
  const renamed = remembering(both, [read("Plants", [], "/home")])!;
  assert.deepEqual(Object.values(renamed.studios).map(({ workstreams }) => workstreams["w-a"]), ["Importer", "Plants"]);
});

test("the oldest tickets are forgotten, but none that is still in use", () => {
  const ids = Array.from({ length: TICKETS_REMEMBERED }, (_, index) => `t-${index}x`);
  const full = remembering(NOTHING, [read("Importer", ids)])!;
  const { tickets } = remembering(full, [read("Importer", [ids[0]!, "t-new"])])!.studios["/work"]!;
  assert.equal(Object.keys(tickets).length, TICKETS_REMEMBERED);
  assert.ok(ids[0]! in tickets && "t-new" in tickets && !(ids[1]! in tickets));
  const tooMany = read("Importer", [...ids, "t-new"]);
  assert.equal(remembering(remembering(full, [tooMany])!, [tooMany]), null);
});
