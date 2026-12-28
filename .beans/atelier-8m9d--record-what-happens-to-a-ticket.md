---
# atelier-8m9d
title: Record what happens to a ticket
status: completed
type: task
priority: high
created_at: 2026-12-28T12:25:25Z
updated_at: 2026-12-28T13:53:40Z
parent: atelier-s98w
---

**Spec:** `docs/specs/2026-12-28-thread-panel-design.md` — Ticket history; Architecture; Error handling

## What to build

Every ticket has a history of structured events, kept with it in the studio. Adding a ticket records its first event, and one command shows a ticket's history. Later commands only have to say what happened.

## Acceptance criteria

- [x] Adding a ticket records a created event with its time, in the same commit as the ticket.
- [x] One command shows a ticket's history, sorted by when things happened, as text and as JSON. It works for an archived ticket.
- [x] A ticket from before this change shows an empty history and gains events from then on.
- [x] An unreadable line is reported and the other events are still shown. Appending to that file is refused, naming it.
- [x] An event of an unknown kind is shown by its kind's name, and is still there after another event is appended.
- [x] When the commit fails, neither the change nor its event remains.
- [x] A test with many processes changing one ticket loses and duplicates no events.

## Constraints

- No rule in the CLI is decided from the history. It says what happened; the current state is looked up.
- Recording an event is part of the same write path as the change it describes, so a command can't do one without the other.

## Notes

- Land this before the tickets for leases, dispatch, reports and waiting. Each of them records its own events.

## Summary of Changes

- Each ticket has a `history.jsonl` beside it. Adding a ticket records a `created` event in the same commit.
- `atelier ticket history <id>` shows it as text or JSON, also for a ticket in the archived inbox. Unreadable lines are reported and unknown kinds are shown.
- `Studio::commit_ticket` writes a ticket and its event together. Later commands pass it their event.
- No command appends to an existing ticket yet, so the tests of appending, including the one with many processes, run in core.
- Lookup by id covers `archive/inbox`. Archived workstreams follow with `atelier-iofa`.
