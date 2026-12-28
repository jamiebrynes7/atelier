---
# atelier-ikmq
title: Dispatch a worker
status: todo
type: task
priority: normal
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-28T12:25:26Z
parent: atelier-s98w
blocked_by:
    - atelier-zua1
    - atelier-vwfn
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — What the CLI enforces; Data: Runs; Workflow: A change run, Briefs, Worker cap; Error handling

## What to build

The thread holding a ticket's lease starts a worker with one command. The CLI writes down a self-contained brief, creates a worktree from the freshly fetched base branch, starts the worker there, and records the run. Change runs and probes both work.

## Acceptance criteria

- [ ] Dispatching creates a run holding its kind, repository, host, base commit, agent, workspace, branch, criteria at dispatch and timestamps, and the frozen brief beside it.
- [ ] The brief contains the goal, criteria, the spec text the thread selected, the base commit, the repository's `brief.md` and the report format, and makes sense without access to the orchestrator repository.
- [ ] The base commit is the remote branch's latest commit, even when the local checkout is behind.
- [ ] A change run for a ticket that isn't `ready` is refused. A probe is allowed for a `draft` in a workstream. Dispatching without the lease is refused.
- [ ] With the host at its cap, dispatch is refused and lists the runs holding slots. The cap defaults to 3 and is set per host. Probes count.
- [ ] A thread can choose another model. Asking for a looser permission mode than the configured one is refused.
- [ ] If any step fails, the worktree, branch and agent created so far are removed and the run is recorded as `failed` with the step that failed.
- [ ] A second dispatch for the same ticket is a new run, and its brief includes what the thread says went wrong before.
- [ ] On a scratch Paseo daemon, archiving the dispatching thread leaves its worker running.
- [ ] The ticket's history records a run starting, and ending when its dispatch fails, in the same commit as the change (see `docs/specs/2026-12-28-thread-panel-design.md`).

## Constraints

- Workers never need the CLI or the orchestrator repository.

## Notes

- Paseo's bundled documentation says archiving an agent also archives its children, and that detaching breaks the link. This was not tested, hence the last criterion.
- Verify in the same scratch session that a worker started this way loads the project's `CLAUDE.md`, and record the result in the PR. If it doesn't, the brief must tell the worker to read it.
- `paseo run` accepts an unknown model without complaint and the worker fails later, so check the model before creating anything.
