---
# atelier-os63
title: Give workers the full change workflow
status: todo
type: task
priority: normal
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-27T23:51:01Z
parent: atelier-s98w
blocked_by:
    - atelier-tl9y
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — Workflow: A change run, Follow-ups, Briefs; Data: Layout

## What to build

The brief for a change run carries the worker's whole workflow, assembled from Atelier's own instructions and the repository's review settings. The worker takes its change through the five stages, stops for the user where it should, and hands over a PR that is ready to merge.

## Acceptance criteria

- [ ] Repository settings choose the code review tool, the subagent review passes and whether UI acceptance applies, and a brief contains only the stages that apply.
- [ ] With review level `light`, the brief leaves out the user's code review and tells the worker to switch to `full` if the change turns out not to be mechanical.
- [ ] The brief tells the worker to return to the UI check when a later fix changes the look, and to the user's code review when a later fix changes behaviour.
- [ ] The brief explains the difference between fix and rethink, says that the user chooses, and says how to end the run on a rethink.
- [ ] The brief says to fix related problems in the same PR, and to propose a follow-up only for separate work that would derail the PR or that needs a decision from the user.
- [ ] The brief says that a lasting design choice becomes an ADR in the same PR.
- [ ] In a scratch project, one worker takes a UI change through all five stages. It stops for both user checks, its PR stays a draft until the last stage, and its report is accepted by the CLI.

## Constraints

- The instructions ship with the CLI, and depend on no skill or file from the user's dotfiles.

## Notes

- Prior art, read-only: the orchestrated-implementer and task-implementer skills in the obelus repository.
