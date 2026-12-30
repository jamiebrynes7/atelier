import assert from "node:assert/strict";
import { test } from "node:test";
import { metadataOf, NO_NOTES, notesIn, type Notes } from "./notes.ts";

const AT = "2026-12-30T10:00:00.000Z";

const NOTES: Notes = {
  request: { ask: "Which one?", requested_at: AT },
  report: { reported_at: AT },
  turn: { phase: "ended", ended_at: AT, has_running_subagent: true, status: { kind: "waiting_on", text: "CI" } },
};

test("notes are read back as they were stored, beside the metadata of others", () => {
  assert.deepEqual(notesIn({ ...metadataOf(NOTES), theirs: 1 }), NOTES);
  assert.deepEqual(notesIn({ theirs: 1 }), NO_NOTES);
  assert.deepEqual(notesIn({ ...metadataOf(NOTES), ...metadataOf({ request: null }) }), { ...NOTES, request: null });
});

test("a note that can't be read counts as none, and the others stay", () => {
  assert.deepEqual(notesIn({ ...metadataOf(NOTES), "atelier.turn": { phase: "ended" } }), { ...NOTES, turn: null });
  const { turn } = NOTES;
  const ofNewerPlugin = { ...turn, status: { kind: "new to us" } };
  assert.deepEqual(notesIn({ ...metadataOf(NOTES), "atelier.turn": ofNewerPlugin }), { ...NOTES, turn: { ...turn, status: null } });
});
