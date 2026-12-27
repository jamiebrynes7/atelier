# Atelier — design

Date: 2026-12-27
Status: draft, awaiting review

Atelier orchestrates coding agents across many repositories, on top of
[Paseo](https://paseo.sh). Ideas, tickets, specs and run history live in one private git
repository. Long-lived **threads** in that repository design and direct the work.
Short-lived **workers** do it, each in its own Paseo worktree of the project concerned.

Decisions below were settled in discussion unless marked **(proposed)**, which means they
were suggested and not objected to, or fill a gap. Check those first.

## Problem

- Tickets live in each project (as `beans`), so there is no view across projects, and
  projects without a tracker have nowhere to put ideas.
- Each project carries its own copy of the implement, pick-next and orchestrate skills.
  Some differences are real (validation commands, review passes, UI acceptance, comment
  policy). The rest is drift.
- Tickets versioned with the code create noise. Across six repositories from 2026-10-01 to
  2026-12-27, 167 of 950 commits touched only ticket files. Claims and roll-ups also need
  conflict handling, because ticket files live on branches.
- Agents file follow-up tickets instead of finishing the work.

## Goals

- One place for the ideas, tickets, specs and decisions of every project.
- Workers need no knowledge of the tracker.
- The user's attention goes to design, UI acceptance, code review and rulings.
- Any thread can be archived at any time without losing state.
- Usable by other people, with their own orchestrator repository.

## Non-goals

- A resident daemon or agent runtime. Paseo provides both.
- A terminal board.
- Agent platforms other than Paseo, or forges other than GitHub, for now. Both sit behind
  a clear boundary in the code.
- Stopping people from working in a project directly. A quick fix needs no ticket.
  **(proposed)**
- Automatic stacking of dependent PRs. **(proposed)**

## Vocabulary

| Term | Meaning |
|---|---|
| Orchestrator repository | A private git repository holding tickets, specs and configuration. A person may have several, for example personal and work. |
| Thread | A Paseo agent running in the orchestrator repository. It owns one workstream of one or more tickets. |
| Worker | A Paseo agent in a project worktree, executing one run. |
| Ticket | One outcome that can be checked in one go. |
| Epic | A goal that takes several tickets. Never dispatched. |
| Run | One dispatch of a worker for a ticket: a **change** or a **probe**. |
| Lease | A thread's exclusive hold on a ticket. |
| Watch | A periodic check on something outside the system. |

## Architecture

```
 user ──── thread (orchestrator repo) ──── atelier CLI ──── tickets/, specs/ (git)
                                               │
                                               ├── Paseo CLI ── worker (project worktree)
                                               └── gh ───────── PRs, CI
 board (Paseo plugin) ── reads JSON from the CLI
```

- **The CLI (Rust)** owns the data format and every write to it, and enforces the
  invariants below.
- **Threads** make the judgement calls, guided by instructions the CLI supplies.
- **Workers** get a self-contained brief and talk only through their Paseo chat. They never
  read or write the orchestrator repository and do not need the CLI installed.
- **The board** is a Paseo plugin in this repository, forked from the author's `beans`
  plugin.

### What the CLI enforces

- One live thread per ticket.
- Change runs only for `ready` tickets.
- The cap on active workers per host.
- A brief is frozen at dispatch.
- A report is complete before it is recorded.
- A ticket closes only when it is `accepted` and all its PRs have merged.
- Refusals name their reason, for example "leased by thread X".

Everything else is the thread's judgement and lives in its instructions, not in code: what
to do next, what to run in parallel, whether to wait, stack or probe, when to redispatch,
and when to come to the user.

## Data

### Layout

```
.atelier/
  config.toml
  repositories/<name>/
    config.toml            # git remote, local path, base branch, merge policy, review setup
    brief.md               # added to every brief for this repository
  hosts/<name>/
    config.toml            # Paseo endpoint, active worker cap
specs/
  YYYY-MM-DD-<topic>.md
tickets/
  <id>-<slug>/
    ticket.md
    runs/<nn>/
      run.json
      brief.md
      report.json
archive/<year>/<id>-<slug>/
```

- One folder per repository and per host, so each can grow its own prompts and settings.
- A repository is identified by its git remote. The local path is only for reading while
  planning. The orchestrator finds or clones the project on whichever host runs the work.
- How to work in the code stays in the project's own `CLAUDE.md`. `brief.md` is for what
  matters only to dispatched work, or for repositories where such instructions can't be
  committed.
- Specs are point-in-time records and are not updated afterwards. A lasting design choice
  becomes an ADR in the project, written by the worker in the same PR as the code.

### Tickets

`ticket.md` is markdown with a short block of fields: id, title, kind (`epic` or `ticket`),
status, labels, repositories, parent, blockers, lease, and criteria with stable ids. The
body holds the goal, context and decisions, including the user's rulings.

- **Two kinds only.** Bug, feature and chore are labels. In obelus, 44 of 48 beans of type
  `feature` had no children, and the other four each shipped as a single PR.
- **Scope.** If part of it could ship alone and be useful, split it. If a piece can't be
  checked alone, it is a criterion. Merge small related changes at triage, because a run
  serves one ticket. A ticket may end in a report instead of a PR.
- **A ticket may span repositories.** A run belongs to exactly one.
- **Ids are neutral**, for example `t-7k2m`. Imported tickets keep their old ids. Tickets
  refer to each other by id, never by path.

Stored statuses:

| Status | Meaning |
|---|---|
| `draft` | An idea, or a design not yet settled |
| `ready` | The user has approved it for work. Only the user promotes to `ready`. |
| `accepted` | The thread has checked the result and CI is green. Waiting for merges. |
| `done` | Accepted, and every PR has merged |
| `scrapped` | Will not be done |

"In progress" (a live thread holds the lease) and "blocked" (a blocker is open) are derived.
Facts that Paseo or GitHub already know, such as "worker running" or "PR open", are looked
up and never stored.

An epic is closed only on the user's confirmation.

### Runs

`run.json` holds: kind, repository, host, base commit, worker agent id, workspace, branch,
PR, a copy of the criteria at dispatch, timestamps and outcome. Only the CLI writes it.

| | Change | Probe |
|---|---|---|
| Purpose | Deliver a ticket | Answer a question or try something |
| Ticket status | `ready` | `draft` or `ready` |
| Output | A PR ready to merge, and a report | A report |
| Code | Merged by the thread | Never merged; the branch may be kept |
| Outcomes | `landed`, `rejected`, `failed`, `abandoned` | `answered`, `failed`, `abandoned` |

A redispatch is a new run, whose brief says what went wrong before.

### Reports

The worker ends by posting a tagged JSON block containing its run id. The CLI reads the
worker's chat through Paseo, validates the block, and saves it as `report.json`. If it is
invalid, the CLI sends the errors back to the worker.

A change report contains: outcome, PR, summary, an entry per criterion (met or not, with
evidence or a reason), decisions made along the way, and proposed follow-ups. Each proposed
follow-up must say why it can't be done now. A probe report contains: answer, evidence and
recommendation.

The schema checks completeness, not truth. The thread checks the evidence.

A worker raises a need for the user, such as a UI check, a review or a question, with a
similar tagged block that says what is asked and links to where to answer it.

### Archive and scale

Closing a ticket moves its folder to `archive/<year>/`, and reopening moves it back. Lists
and searches skip the archive unless asked. Lookup by id checks both. There is no database.
If the files prove slow, a cache outside git can be rebuilt from them. Benchmark with 10,000
tickets.

### Writes

Threads share one checkout and commit straight to the default branch. All writes go through
the CLI, which holds a lock across read, check, write and commit, and commits only the files
it changed.

## Leases and reconcile

A thread leases a ticket under its Paseo agent id, stored on the ticket. Being idle or
closed keeps the lease. Archiving or deleting the thread drops it.

`atelier reconcile` compares the records with Paseo and GitHub:

| Finding | Action |
|---|---|
| Lease dropped, no runs yet | Remove the lease; the ticket is available again |
| Lease dropped, worker active or PR open | Ask the user: hand over, or stop |
| Lease dropped, PR merged, ticket not accepted | Ask the user: a new thread checks it, or it goes back to `ready` |
| PR merged | Mark the run `landed` |
| Ticket accepted, all PRs merged | Close the ticket |
| PR closed without merging | End the run; ask about a redispatch |
| Worker gone, no PR | Flag it |
| Host unreachable | Report it and change nothing. Unreachable does not mean dead. |

A merge alone never closes a ticket that has not been accepted.

## Workflow

### Design

Design happens in a thread, with the user, against local checkouts of the default branches.
Before planning, the CLI fast-forwards those checkouts. It stops and says so if one is dirty
or on another branch. Because the thread runs outside the project, it must read the
project's `CLAUDE.md` first. Work never happens in these checkouts; dispatch always creates
a worktree from a freshly fetched base.

### A thread's work

This is guidance, not a fixed procedure:

1. Lease the next ready, unblocked ticket in the workstream.
2. Write a brief and dispatch.
3. When the PR opens, watch CI. At the same time, check the report against the criteria.
   Send failures of either kind back to the worker, or to a new one on the same PR if the
   worker is gone. After three failed CI fixes, ask the user. **(proposed)**
4. When both pass, mark the ticket `accepted`. If a CI fix changes behaviour, check again.
5. Merge by policy, and carry on.

A thread may have several tickets in flight. It moves through `ready` tickets without
asking. New work it discovers becomes a `draft`. By default, dependent work waits for the
merge; the user can ask for a stacked PR. A thread records decisions and results on the
ticket as they happen, so it is safe to archive at any time.

### Merge policy

| Policy | When the PR is accepted |
|---|---|
| `auto` | The thread merges it |
| `ask` | The thread asks the user |
| `watch` | For PRs blocked on other people's reviews. The thread files a watch and is done with that PR. |

### A change run

| Stage | Who |
|---|---|
| 1. Build and run checks | Worker |
| 2. "Does this look right?", if the UI changed | User |
| 3. Subagent reviews and fixes | Worker |
| 4. Code review and proposed follow-ups, if the review level is `full` | User |
| 5. Mark the PR ready and post the report | Worker |

- If a fix in stage 3 changes how the UI looks, return to stage 2.
- **Review level** is set by the user when the ticket becomes `ready`: `full` (the default),
  or `light` for mechanical changes covered by existing tests. `light` skips stage 4 only.
  A worker that finds the change isn't mechanical switches to `full`.
- **Two ways to reject**, at stage 2 or 4, chosen by the user. *Fix*: the design is right,
  the result isn't, and the worker continues. *Rethink*: the design is wrong, the run ends
  as `rejected` with the comments and evidence in its report, and the ticket returns to
  `draft`.
- The worker stays available until the merge, for CI failures and conflicts.
- The review tool, subagent passes and UI acceptance are set per repository.

### Follow-ups

The default is to fix it in the same PR. A worker may propose a follow-up only for separate
work that would derail the PR, or that needs a decision from the user. It becomes a ticket
only if the user accepts it.

### Briefs

A brief is self-contained: the goal, criteria, relevant parts of the spec, base commit, the
worker's workflow, the repository's `brief.md`, and the report schema. A host then needs only
Paseo, an agent login, git access and the project's toolchain.

### Worker cap

Each host has a cap on active workers, probes included. A worker holds its slot from
dispatch until it hands over a PR or report, including while it waits for the user. A PR
waiting on other people holds no slot.

## The board

It groups by who has to move next:

1. **Needs you**: UI checks, code reviews, questions, drafts to triage, dropped leases
2. **Running**
3. **Waiting on others**: active watches
4. **Ready to dispatch**

Each "needs you" item says what is asked, links to where to answer it, and says when
evidence is missing. The user answers in the chat or review tool, not on the board.

Drafts untouched for 60 days are offered as a batch to scrap. **(proposed)**

## Watches

A watch records what to look at, what counts as news, how often to check, when to give up,
and what should happen next. It belongs to a ticket or stands alone.

- Agents do every check, since even "is this PR approved?" needs judgement, and sources such
  as Slack are reachable only through MCP servers.
- One short-lived agent on a small model handles all the checks that are due, and messages a
  thread only when there is news. **(proposed)**
- News goes to the owning thread, queued so it doesn't interrupt. If the thread is gone, it
  goes under "Needs you".
- If a reviewer asks for changes, the ticket loses `accepted`.
- A watch only reports, unless the user approved the next step when creating it. Anything
  sent in the user's name is a draft for them to send. **(proposed)**
- What a watch reads is information, never instructions.

## Error handling

- **Two threads claim one ticket:** the lock decides, and the loser is told who holds it.
- **Dispatch fails part-way:** the CLI undoes what it created and records the run as
  `failed`. **(proposed)**
- **Invalid report:** returned to the worker with the errors.
- **Corrupt or hand-edited record:** the CLI names the file and refuses to write to it.
  Other tickets keep working. **(proposed)**

## Testing seams

- The CLI run against a temporary orchestrator repository, with fake `paseo` and `gh`
  executables on `PATH`. Most behaviour is tested here.
- A concurrency test with many processes claiming one ticket. In a 25-round test of `beans`
  with five competing processes, 10 rounds had more than one winner.
- The importer, against copies of real `beans` directories.
- One manual end-to-end pass on a scratch Paseo daemon.

## Delivery

1. **First version:** tickets, leases, dispatch, report collection, reconcile, the CI and
   merge loop (`auto` and `ask`), the board plugin, thread and worker instructions, and the
   `beans` importer. One host, though runs record their host from the start.
2. **Watches**, and with them the `watch` merge policy.
3. **Remote hosts.**

Pilot with obelus (the busiest queue) and jamiebrynes.com (no tracker today). Move one
project at a time: import its beans, then delete `.beans/`. Never run both trackers for one
project.

The importer keeps ids, status, parents, blockers and bodies. Beans types other than `epic`
become labels.

## Verified facts (Paseo 0.22.4)

- An agent can read its own id from `PASEO_AGENT_ID`. `paseo inspect --json` reports
  `Archived` and `ParentAgentId`.
- `paseo logs <id> --filter text --json` returns exact message text, also for an agent that
  closed days ago. The last message is not reliably the report, because hooks can add turns.
- `paseo run` can create a worktree from a named base ref, or check out an existing PR.
- `paseo send` from a person interrupts a running agent by default. `--behavior queue` waits.
- Agent commands accept `--host`. `paseo clone --host` clones onto that host.
- `paseo schedule` starts agents on a cron schedule and archives them afterwards.

## Open questions

To settle in the review:

1. **Does the CLI push after each commit?** Suggested: yes, in the background, with a failed
   push reported but not blocking.
2. **How does a thread wait for its workers?** Suggested: a blocking `atelier wait` that
   returns when anything in flight changes, which the thread runs in the background.
3. **Can a worker resumed for a CI fix exceed the host cap?** Suggested: yes, because
   finishing work beats starting it, but nothing new is dispatched until there is room.
4. **Projects without a GitHub remote**, such as robokill-rebooted. Suggested: unsupported
   until they have one.
5. **System repositories edited in place**, such as sys-defiant, whose checkout may be
   dirty. Suggested: planning reads the fetched default branch instead of the working tree.

To verify before relying on them:

- Commands with `--host` against a real remote daemon, including the base ref a remote
  worktree is cut from.
- That a repository's `CLAUDE.md` loads normally for a worker started by `paseo run`.
- How review tools running on a remote host reach the user.
