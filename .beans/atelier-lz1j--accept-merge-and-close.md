---
# atelier-lz1j
title: Accept, merge and close
status: todo
type: task
priority: normal
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-28T12:25:26Z
parent: atelier-s98w
blocked_by:
    - atelier-1r9z
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — What the CLI enforces; Data: Tickets, Runs; Workflow: A thread's work, Merge policy, A change run

## What to build

The end of the normal path. When the report is in and CI is green, the thread accepts the ticket. Its PRs are merged by the repository's policy, the ticket closes into the archive, and the worker is cleaned up.

## Acceptance criteria

- [ ] The CLI shows a run's PR and CI state as looked up from GitHub at that moment.
- [ ] Accepting is refused, with the reason, when a counted run has no saved report or its CI is failing or still running.
- [ ] Under `auto`, an accepted ticket's PR is merged by one command. Under `ask`, the same command refuses until told that the user approved.
- [ ] Merging a ticket that isn't accepted is refused.
- [ ] After a merge the run is `landed`. Once every counted PR has merged, the ticket is `done` and archived. With PRs in two repositories, it stays `accepted` until both have merged.
- [ ] PRs of `rejected`, `failed` or `abandoned` runs do not keep a ticket open. A ticket answered by a report alone closes on acceptance.
- [ ] When a run ends, its worker and workspace are archived, unless that would lose uncommitted or unpushed work, in which case they are kept and listed.
- [ ] When a workstream's last open ticket closes, the workstream is listed as waiting for the user to confirm.
- [ ] The ticket's history records acceptance, closing and a run ending, in the same commit as the change (see `docs/specs/2026-12-28-thread-panel-design.md`).

## Constraints

- Whether a PR is open or CI is green is never stored.

## Notes

- Marking a repository with the `watch` policy is not supported in this version. Refuse it with a message that says so.
