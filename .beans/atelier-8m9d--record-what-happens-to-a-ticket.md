---
# atelier-8m9d
title: Record what happens to a ticket
status: in-progress
type: task
priority: high
created_at: 2026-12-28T12:25:25Z
updated_at: 2026-12-28T12:40:16Z
parent: atelier-s98w
---

**Spec:** `docs/specs/2026-12-28-thread-panel-design.md` — Ticket history; Architecture; Error handling

## What to build

Every ticket has a history of structured events, kept with it in the studio. Adding a ticket records its first event, and one command shows a ticket's history. Later commands only have to say what happened.

## Acceptance criteria

- [ ] Adding a ticket records a created event with its time, in the same commit as the ticket.
- [ ] One command shows a ticket's history, sorted by when things happened, as text and as JSON. It works for an archived ticket.
- [ ] A ticket from before this change shows an empty history and gains events from then on.
- [ ] An unreadable line is reported and the other events are still shown. Appending to that file is refused, naming it.
- [ ] An event of an unknown kind is shown by its kind's name, and is still there after another event is appended.
- [ ] When the commit fails, neither the change nor its event remains.
- [ ] A test with many processes changing one ticket loses and duplicates no events.

## Constraints

- No rule in the CLI is decided from the history. It says what happened; the current state is looked up.
- Recording an event is part of the same write path as the change it describes, so a command can't do one without the other.

## Notes

- Land this before the tickets for leases, dispatch, reports and waiting. Each of them records its own events.
