---
# atelier-v0hy
title: See who has to move next on the board
status: todo
type: task
priority: normal
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-28T12:25:27Z
parent: atelier-s98w
blocked_by:
    - atelier-h9c9
    - atelier-o3ct
    - atelier-1176
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — The board

## What to build

A screen in the Atelier Paseo plugin, showing the orchestrator repository grouped by who has to move next. It reads JSON from the CLI and changes nothing.

## Acceptance criteria

- [ ] The board is a full-page screen, opened from Inbox in the sidebar. It shows Needs you, Running, Waiting on others and Ready to dispatch, in that order. Without a studio, it says so.
- [ ] Needs you shows worker requests, drafts to triage, dropped leases and other reconcile decisions, PRs waiting for a merge decision, and workstreams to confirm.
- [ ] Each Needs you item says what is asked and links to where to answer it, and says so when evidence or the link is missing.
- [ ] Running shows active runs with their ticket, repository and how long they have been going. Ready to dispatch shows `ready`, unblocked, unleased tickets by priority.
- [ ] Drafts untouched for 60 days appear as one item that offers them as a batch to scrap.
- [ ] Opening a ticket shows its description, criteria and workstream, then its history from creation, drawn as in the thread panel (see `docs/specs/2026-12-28-thread-panel-design.md`).
- [ ] A change made through the CLI shows up without reloading the board.
- [ ] When the CLI is missing or fails, the board shows its error message.

## Constraints

- The user answers in the chat or review tool, not on the board.

## Notes

- It is part of the plugin that `atelier-o3ct` creates. Where it opens is decided in `docs/specs/2026-12-28-sidebar-design.md`.
- Waiting on others stays empty until watches exist.
- Paseo and GitHub lookups are slow compared with file reads, so one unreachable service should not blank the whole board.
