---
# atelier-uy5z
title: Wait for workers without polling
status: todo
type: task
priority: normal
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-28T12:25:26Z
parent: atelier-s98w
blocked_by:
    - atelier-lz1j
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — Workflow: A thread's work

## What to build

A thread runs `atelier wait` in the background and ends its turn. The command returns when something the thread has in flight changes, and says what, so the thread wakes only when there is something to do.

## Acceptance criteria

- [ ] It returns for each of: a report, a request for the user, CI finishing, a merge, and a worker that has stopped without a report. The output names the ticket, run and event, and has a JSON form.
- [ ] A change that happened between two waits is returned by the next one at once, and each event is returned only once.
- [ ] Several changes at the same time are all returned together.
- [ ] Only the calling thread's tickets are watched.
- [ ] With nothing in flight, it returns immediately and says so. An optional timeout returns with no events.
- [ ] A short Paseo or GitHub outage doesn't end the wait or produce a false event.
- [ ] Each outside event it returns, as listed in the spec, is recorded in the ticket's history before it is returned, with the time it happened. A check that finds several makes one commit (see `docs/specs/2026-12-28-thread-panel-design.md`).
- [ ] An event that another command recorded first is still returned by the owning thread's next wait.
- [ ] If recording fails, the event is not returned, and the next check tries again.
- [ ] The command that shows a ticket's history includes newer outside events, marked as not yet recorded, without recording them.

## Notes

- The wake-up relies on the agent's harness reporting when a background command exits. The existing obelus task-orchestrator skill already works this way, and its waiting step is useful prior art.
