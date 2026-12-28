---
# atelier-tl9y
title: Send work back, or reject it
status: todo
type: task
priority: normal
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-28T12:25:26Z
parent: atelier-s98w
blocked_by:
    - atelier-1r9z
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — Workflow: A thread's work, A change run, Worker cap

## What to build

What happens when a result isn't right. The thread sends a CI failure, conflict or unmet criterion back to the same worker, replaces a worker that is gone, or ends the run because the design was wrong.

## Acceptance criteria

- [ ] Resuming a worker through the CLI delivers the message and makes the worker hold a host slot again until its next report.
- [ ] With the host full, the resume is recorded as waiting and the thread is told. When a slot frees, waiting resumes go ahead of new dispatches.
- [ ] A resumed worker's new report replaces the old one for the run, and git history keeps the earlier version.
- [ ] If the worker is archived or deleted, the thread can start a new one on the same PR. That is a new run with its own brief, the old run ends as `abandoned`, and the PR counts once.
- [ ] Rejecting a run records it as `rejected` with the user's comments, returns its ticket to `draft` and frees the slot.
- [ ] The number of CI fix attempts for a PR is shown, and carries over to a replacement worker. After three failed attempts, the CLI says that the user should be asked.
- [ ] The ticket's history records a worker being resumed and why, and a run ending, in the same commit as the change (see `docs/specs/2026-12-28-thread-panel-design.md`).

## Notes

- The user chose that resumed workers wait for a slot instead of exceeding the cap.
- Threads message workers for this through the CLI, not through Paseo directly, or the cap can't hold.
