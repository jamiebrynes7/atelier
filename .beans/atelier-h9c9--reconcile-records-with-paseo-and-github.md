---
# atelier-h9c9
title: Reconcile records with Paseo and GitHub
status: todo
type: task
priority: normal
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-27T23:51:01Z
parent: atelier-s98w
blocked_by:
    - atelier-lz1j
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — Leases and reconcile; Error handling

## What to build

One command compares Atelier's records with what Paseo and GitHub say. It makes the safe corrections itself and lists the rest as decisions for the user, in text and JSON.

## Acceptance criteria

- [ ] Each row of the spec's reconcile table has a test that sets up the finding and observes the stated action.
- [ ] A PR merged by hand on GitHub closes its accepted ticket, and leaves an unaccepted one open and listed.
- [ ] Findings that need the user change nothing, and each states what is being asked.
- [ ] An accepted ticket whose thread is gone and whose PR is still open is listed as needing a merge.
- [ ] With Paseo or GitHub unreachable, the command says so and changes nothing that depends on it.
- [ ] Running it twice in a row makes no changes the second time.

## Notes

- Handing a ticket over to a new thread must be possible from the finding, while its worker keeps running.
