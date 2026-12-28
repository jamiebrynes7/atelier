---
# atelier-eqkd
title: Archive threads safely from the sidebar
status: todo
type: task
priority: normal
created_at: 2026-12-28T11:58:13Z
updated_at: 2026-12-28T11:58:14Z
parent: atelier-s98w
blocked_by:
    - atelier-gh4u
    - atelier-elo0
---

**Spec:** `docs/specs/2026-12-28-sidebar-design.md` — Layout; Threads that go away

## What to build

The user can archive threads from the sidebar without leaving a run behind, and is warned before archiving a workspace that has work going on.

## Acceptance criteria

- [ ] A menu on a thread, opened by right-click or long press, archives it. If it has active runs or unaccepted PRs, it first offers to hand over, to stop the runs, or to cancel.
- [ ] Stopping ends each run as abandoned and archives its worker, unless that would lose uncommitted or unpushed work, in which case it says so. PRs stay open.
- [ ] A menu on a workstream shows its finished threads, and archives them all without touching unfinished ones.
- [ ] Archiving a workspace in Paseo warns, and does nothing until confirmed, if it holds a thread with active runs or a worker that has not handed over.
- [ ] Archiving a busy thread through Paseo itself starts its replacement without a manual reconcile. If that fails, Needs you says which ticket has no thread.

## Constraints

- The plugin changes studio data only through CLI commands.

## Notes

- Verify that such a menu can be built with what Paseo lets plugins import.
