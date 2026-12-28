---
# atelier-elo0
title: Replace a thread that was archived mid-run
status: todo
type: task
priority: normal
created_at: 2026-12-28T11:58:13Z
updated_at: 2026-12-28T12:25:26Z
parent: atelier-s98w
blocked_by:
    - atelier-h9c9
---

**Spec:** `docs/specs/2026-12-28-sidebar-design.md` — Threads that go away

## What to build

Every active run has a thread. When a thread is archived while its work is still going, reconcile starts a new one that carries on.

## Acceptance criteria

- [ ] After a thread with an active worker, or an open PR on a ticket that isn't accepted, is archived or deleted, `atelier reconcile` starts a thread with the same name that holds all its leases.
- [ ] The new thread's first message holds the handover listed in the spec, and tells it to check each run before acting.
- [ ] The workers keep running, and their thread label names the new thread.
- [ ] Two reconciles at the same time start one replacement, and a later one starts none.
- [ ] If the old thread's workspace was archived too, the replacement runs in a new one on the studio.
- [ ] If the replacement can't be started, the leases are unchanged and the finding is reported with the reason.
- [ ] The same handover can be asked for by command for a thread that is still live, which is archived once the new one holds the leases.
- [ ] With Paseo unreachable, nothing is replaced.
- [ ] On a scratch Paseo daemon, a replacement finishes a run that its predecessor started.
- [ ] The ticket's history records the handover with both threads, in the same commit as the change (see `docs/specs/2026-12-28-thread-panel-design.md`).
- [ ] The handover includes the history of each ticket.
