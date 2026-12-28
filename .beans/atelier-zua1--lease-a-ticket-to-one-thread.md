---
# atelier-zua1
title: Lease a ticket to one thread
status: todo
type: task
priority: normal
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-28T12:25:26Z
parent: atelier-s98w
blocked_by:
    - atelier-iofa
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — What the CLI enforces; Leases and reconcile; Testing seams

## What to build

A thread claims a ticket under its Paseo agent id before working on it. Any other live thread is refused and told who has it.

## Acceptance criteria

- [ ] Claiming a `ready` ticket from inside a Paseo agent records that agent's id on the ticket, and the ticket is then shown as in progress.
- [ ] A second live thread's claim is refused with the holder's id. The holder claiming again succeeds and changes nothing.
- [ ] When the holder is idle or closed, the claim still stands. When it is archived or deleted, the ticket is shown as having a dropped lease.
- [ ] When Paseo cannot be reached, no lease is treated as dropped.
- [ ] A `draft` in a workstream can be leased, and a `draft` in the inbox is refused with the reason.
- [ ] Claiming outside a Paseo agent is refused with the reason. The holder can release its lease.
- [ ] A test with many processes claiming one ticket has exactly one winner in every one of at least 25 rounds.
- [ ] The ticket's history records leasing and releasing, in the same commit as the change (see `docs/specs/2026-12-28-thread-panel-design.md`).

## Notes

- An agent reads its own id from `PASEO_AGENT_ID`, and `paseo inspect --json` reports `Archived`.
- What happens to a dropped lease with runs or PRs belongs to the reconcile ticket.
