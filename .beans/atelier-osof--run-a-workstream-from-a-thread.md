---
# atelier-osof
title: Run a workstream from a thread
status: todo
type: task
priority: normal
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-28T11:58:15Z
parent: atelier-s98w
blocked_by:
    - atelier-tl9y
    - atelier-h9c9
    - atelier-uy5z
    - atelier-os63
    - atelier-elo0
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — Architecture; Workflow: Design, A thread's work, Merge policy; Testing seams

## What to build

The CLI supplies the instructions that turn a Paseo agent in the orchestrator repository into a thread. With them it can design with the user, then take a workstream's tickets from `ready` to merged PRs, coming back to the user only when it should.

## Acceptance criteria

- [ ] An agent started in an initialised orchestrator repository is pointed to the thread instructions, and one CLI command prints them.
- [ ] The instructions cover design against refreshed checkouts, reading the project's `CLAUDE.md` first, specs as point-in-time records, triage, and the thread's loop.
- [ ] They state which decisions belong to the user: marking tickets `ready`, closing workstreams, merging under `ask`, accepting follow-ups, and what to do after three failed CI fixes.
- [ ] They tell the thread to check a report's evidence against the criteria while CI runs, and to record decisions and rulings on the ticket as they happen.
- [ ] On a scratch Paseo daemon with a scratch GitHub project, one thread takes a workstream of at least two tickets, one blocked by the other, to merged PRs and an archived workstream. The user only gives design answers, approvals and reviews.
- [ ] In the same pass, the thread is archived while a worker is running, and the replacement that reconcile starts finishes the workstream.

## Constraints

- The instructions ship with the CLI, and depend on no skill or file from the user's dotfiles.
- Guidance stays in the instructions. Only the rules listed in the spec under What the CLI enforces are enforced in code.

## Notes

- Prior art, read-only: the task-orchestrator skill in the obelus repository.
