---
# atelier-iofa
title: Triage tickets into workstreams and close them
status: in-progress
type: task
priority: high
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-28T13:57:26Z
parent: atelier-s98w
blocked_by:
    - atelier-u9ou
    - atelier-8m9d
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — Data: Tickets, Workstreams, Inbox, Archive and scale, Writes

## What to build

The full life of a ticket and a workstream without any agents involved. The user and a thread turn inbox drafts into a workstream with a goal and specs, order the tickets with blockers, mark them `ready`, and eventually close or scrap them, with the archive kept in step.

## Acceptance criteria

- [ ] A workstream can be created, and tickets moved from the inbox into it and between workstreams, keeping their ids.
- [ ] A ticket body, workstream body or spec edited as a file is committed by a CLI command that takes the named files. Other modified files stay uncommitted.
- [ ] That command refuses, naming the field, when a structured field was changed by hand.
- [ ] Criteria can be added to a ticket, and their ids stay the same when others are added, reworded or removed.
- [ ] Marking a ticket `ready` records a review level, `full` unless `light` is given. It works in a workstream and in the inbox.
- [ ] A ticket with an open blocker is shown as blocked, and stops being shown so once the blocker closes. Unknown blocker ids are refused.
- [ ] Scrapping a ticket moves its folder under the archive while its workstream stays open. Default lists and searches then omit it, and lookup by id still finds it.
- [ ] Marking a workstream `done` or `scrapped` is refused while it has open tickets, and names them. Otherwise its remaining folder is archived.
- [ ] Reopening an archived ticket restores it, and reopens its workstream if that was closed.
- [ ] A repeatable benchmark lists, searches and looks up by id over 10,000 generated tickets, and its results are recorded in the PR.
- [ ] The ticket's history records every change of status, including scrapping and reopening, in the same commit as the change (see `docs/specs/2026-12-28-thread-panel-design.md`).

## Constraints

- Reaching `done` normally goes through `accepted`, which is a separate ticket. Do not add a way to skip it.

## Notes

- Only the user approves `ready` and closes a workstream. The CLI cannot tell who is asking, so its help text and refusals should say so, and the thread instructions carry the rule.
