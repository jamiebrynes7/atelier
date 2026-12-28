---
# atelier-iofa
title: Triage tickets into workstreams and close them
status: completed
type: task
priority: high
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-28T14:08:23Z
parent: atelier-s98w
blocked_by:
    - atelier-u9ou
    - atelier-8m9d
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — Data: Tickets, Workstreams, Inbox, Archive and scale, Writes

## What to build

The full life of a ticket and a workstream without any agents involved. The user and a thread turn inbox drafts into a workstream with a goal and specs, order the tickets with blockers, mark them `ready`, and eventually close or scrap them, with the archive kept in step.

## Acceptance criteria

- [x] A workstream can be created, and tickets moved from the inbox into it and between workstreams, keeping their ids.
- [x] A ticket body, workstream body or spec edited as a file is committed by a CLI command that takes the named files. Other modified files stay uncommitted.
- [x] That command refuses, naming the field, when a structured field was changed by hand.
- [x] Criteria can be added to a ticket, and their ids stay the same when others are added, reworded or removed.
- [x] Marking a ticket `ready` records a review level, `full` unless `light` is given. It works in a workstream and in the inbox.
- [x] A ticket with an open blocker is shown as blocked, and stops being shown so once the blocker closes. Unknown blocker ids are refused.
- [x] Scrapping a ticket moves its folder under the archive while its workstream stays open. Default lists and searches then omit it, and lookup by id still finds it.
- [x] Marking a workstream `done` or `scrapped` is refused while it has open tickets, and names them. Otherwise its remaining folder is archived.
- [x] Reopening an archived ticket restores it, and reopens its workstream if that was closed.
- [x] A repeatable benchmark lists, searches and looks up by id over 10,000 generated tickets, and its results are recorded in the PR.
- [x] The ticket's history records every change of status, including scrapping and reopening, in the same commit as the change (see `docs/specs/2026-12-28-thread-panel-design.md`).

## Constraints

- Reaching `done` normally goes through `accepted`, which is a separate ticket. Do not add a way to skip it.

## Notes

- Only the user approves `ready` and closes a workstream. The CLI cannot tell who is asking, so its help text and refusals should say so, and the thread instructions carry the rule.

## Summary of Changes

- `atelier workstream` adds, lists, shows, renames, closes and reopens workstreams.
- `atelier ticket` gains `move`, `ready`, `block`, `unblock`, `criterion`, `scrap` and `reopen`, and `list` can search, filter by workstream and include the archive.
- `atelier commit` commits hand edits to the text of tickets, workstreams and specs, and refuses changed fields.
- Criteria are numbered and never reuse an id. A reopened ticket is always a draft. The user chose both.
- `cargo bench -p atelier-core --bench tickets` measures 10,000 tickets. Results are in the PR.
