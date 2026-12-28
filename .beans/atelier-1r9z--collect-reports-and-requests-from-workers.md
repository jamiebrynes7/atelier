---
# atelier-1r9z
title: Collect reports and requests from workers
status: todo
type: task
priority: normal
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-28T12:25:26Z
parent: atelier-s98w
blocked_by:
    - atelier-ikmq
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — Data: Reports; Architecture: What the CLI enforces

## What to build

The CLI reads a worker's chat, finds its report, checks that it is complete and stores it with the run. An incomplete report goes back to the worker with the errors. A worker's request for the user, such as a UI check or a question, is found the same way and listed.

## Acceptance criteria

- [ ] A complete change or probe report is saved with its run, also when later messages follow it in the chat and when the worker's agent has closed.
- [ ] A report missing an answer for any criterion in the run, evidence for a met one, a reason for an unmet one, or the reason a follow-up can't be done now, is not saved, and the worker receives a message naming each problem.
- [ ] A block tagged with another run's id is ignored.
- [ ] When a worker posts a corrected report, the corrected one is saved.
- [ ] A saved report ends the worker's hold on its host slot.
- [ ] A valid probe report marks its run `answered`.
- [ ] Open requests are listed across all active runs, each with what is asked and the link to answer it. One without a link is listed as missing it.
- [ ] A request stops being listed once the worker posts a closing block for it, posts a newer request, or reports.
- [ ] The ticket's history records a report with its criteria met and in total, or a probe's answer, in the same commit as the change (see `docs/specs/2026-12-28-thread-panel-design.md`).

## Notes

- The approved breakdown settled when a request clears. The spec doesn't say.
- A change run can also end by reporting that it was rejected or that it failed, in which case there may be no PR. The report format must allow for this.
- `paseo logs <id> --filter text --json` returns exact message text. The last message is not reliably the report, because hooks can add turns.
