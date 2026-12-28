---
# atelier-v0hy
title: See who has to move next on the board
status: todo
type: task
priority: normal
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-27T23:51:01Z
parent: atelier-s98w
blocked_by:
    - atelier-h9c9
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — The board

## What to build

A Paseo plugin in this repository, forked from the user's beans plugin, showing the orchestrator repository grouped by who has to move next. It reads JSON from the CLI and changes nothing.

## Acceptance criteria

- [ ] Opened in an orchestrator repository's workspace, the board shows Needs you, Running, Waiting on others and Ready to dispatch, in that order. Elsewhere it says that there is no orchestrator repository.
- [ ] Needs you shows worker requests, drafts to triage, dropped leases and other reconcile decisions, PRs waiting for a merge decision, and workstreams to confirm.
- [ ] Each Needs you item says what is asked and links to where to answer it, and says so when evidence or the link is missing.
- [ ] Running shows active runs with their ticket, repository and how long they have been going. Ready to dispatch shows `ready`, unblocked, unleased tickets by priority.
- [ ] Drafts untouched for 60 days appear as one item that offers them as a batch to scrap.
- [ ] Opening a ticket shows its body, criteria, workstream and run history with reports.
- [ ] A change made through the CLI shows up without reloading the board.
- [ ] When the CLI is missing or fails, the board shows its error message.
- [ ] The plugin builds from this repository's flake, and CI runs its type check and tests.

## Constraints

- The user answers in the chat or review tool, not on the board.

## Notes

- The plugin to fork is `ts/paseo-plugin-beans` in the user's dotfiles checkout, which is read-only.
- Waiting on others stays empty until watches exist.
- Paseo and GitHub lookups are slow compared with file reads, so one unreachable service should not blank the whole board.
