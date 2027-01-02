# Atelier — design

Date: 2026-12-27
Status: approved

> **Changed on 2026-12-29, with `atelier run continue` and `atelier run end`:**
>
> - Workers are not resumed. When a PR needs more work, a new worker goes on in the same workspace, on
>   the same branch and PR, with a short brief. That is a run of its own. It says in `run.json` which run
>   it `continues`, why, and from which commit. An earlier run that has reported stays open, and both
>   land with the PR.
> - Nothing queues for a slot. With the host full, `run continue` is refused like `run start`. A run that
>   continues one whose worker still held a slot takes over that slot.
> - A fourth run for a failed CI on the same PR needs the user's approval, given as `--approved`.
> - How to work in such a run is a text of its own, `instructions/continue.md`.
> - `atelier run end` ends a run by hand as `abandoned` or `rejected`, with the runs that it continued.
> - The runs of a ticket in one repository share one workspace. A new attempt gets a new branch from the
>   latest base in the same worktree, and only once the earlier run has ended. So a ticket has at most
>   one run or line of runs open for each repository, and delivers one PR there.
> - Workspaces are archived when the ticket closes, and not when a run ends. An earlier worker is archived
>   alone, once the next one in its workspace has started.

> **Changed on 2026-12-29, with tickets for probes:**
>
> - A ticket has a `kind`, `change` or `probe`, and its runs are of that kind. Without the field it is a
>   change. "One kind" under Tickets is about bug, feature and chore, which are still labels.
> - A probe no longer runs on the ticket that needs its answer, but on one of its own that blocks it. That
>   ticket has to be `ready`, so nothing runs on a `draft`. It has no review level.
> - A probe's ticket ends with a short `outcome.md` beside `ticket.md`: the answer, what the user decided
>   because of it, what is still uncertain, and the branch if one was pushed. Accepting the ticket saves
>   it and closes the ticket as `done`, without passing through `accepted`.
> - A brief also holds the outcome of each `done` probe that directly blocks the ticket.
> - Tickets from before this can have runs of both kinds. They count as changes.

> **Changed on 2026-12-29, with `atelier reconcile`:** the table under "Leases and reconcile" no longer
> holds.
>
> - It looks only at open tickets without a live thread: the holder of the lease is archived or deleted,
>   or there is no lease but a run that has not ended, or one that landed. `atelier wait` and `ticket merge`
>   cover the others.
> - It corrects three things itself. It removes the lease if no run and no PR is open. It returns an
>   `accepted` ticket to `ready` once all its PRs were merged at the accepted commits, and only then are the
>   runs `landed`. It ends a run as `failed` if its start was interrupted.
> - Everything else is listed with what the user can do, and changes no field and no run: work is open
>   without a thread, an `accepted` ticket isn't merged yet, a PR was merged that wasn't accepted, a PR was
>   closed, or a worker is gone and never reported.
> - An `accepted` ticket with an open PR keeps its lease, because a later command needs to know who held
>   it. A closed PR doesn't end its run: a PR can be reopened, an ended run can't.
> - Of a run that ended without landing, only an open PR still counts. One that was closed or merged later
>   keeps no lease and is not listed, because the run was given up on purpose.
> - A start holds a lock from before its run is recorded until its worker is, or until it has failed and
>   cleaned up. The operating system releases it when the process dies, so a run without a worker and
>   without that lock was interrupted, whatever its age.
> - What it can't check is named, changes nothing, and makes it exit with an error.

> **Changed on 2026-12-30, with one workstream per thread:** a thread serves one workstream, and names
> itself. See "One workstream per thread" under "Leases and reconcile".

> **Changed on 2027-01-01, with kinds of tickets:** this replaces "One kind" under Tickets, and the note
> above that a ticket's `kind` is `change` or `probe`.
>
> - A ticket's kind says what sort of work it is: `feature`, `bug`, `refactor`, `chore`, `probe` or `idea`.
>   Each kind has a text on what a ticket needs before it is ready, for the thread. It can have another on how
>   to go about the work and prove it, which becomes the section "This kind of work" of the worker's brief.
> - A kind delivers a pull request or an answer, and that picks the lifecycle. The runs are still of the kind
>   `change` or `probe`, and record the ticket's kind as `ticket_kind`. An `idea` delivers nothing, so it can't
>   be ready. New tickets are ideas.
> - The kind can change while the ticket is open and has no open run. To a kind that delivers something else,
>   it changes only on a draft that never had a run.
> - A ticket from before this has no kind, and counts as delivering a pull request. It needs a kind before it
>   can be made ready or start a run, but a run that was open goes on and lands.
> - An import makes bugs and features of beans of these types. Other open beans become ideas.

> **Changed on 2027-01-01, with kinds of a studio's own:** the kinds above are the built-in ones.
>
> - A folder `kinds/<name>/` in the studio defines a kind, with `config.toml` (`description` and `delivers`),
>   `ready.md` and `work.md`. Named like a built-in kind, it replaces only the files that it has. It can't
>   change what that kind delivers, and `idea` can't be replaced.
> - A kind picks one of the two lifecycles and can't define one. Nothing in its texts is enforced.
> - The files are read as they are, committed or not. A broken kind is refused wherever it is used and never
>   falls back to the built-in one, but what is open can still be reported, accepted and merged.
> - If a kind changes what it delivers, a ticket that had runs goes by its newest one, and starts no other. Its
>   open run can still be continued, without the kind's text.

> **Changed on 2027-01-02, with the look of a kind:** each kind has an icon and a color, which `atelier kind list`
> prints and the backlog shows.
>
> - `icon` and `color` in a kind's `config.toml` are optional, also for a built-in kind. An icon is a name from
>   lucide.dev, and a color one of nine names, because one color code rarely reads well in both themes.
> - `atelier commit` refuses a name that can't be right. Anywhere else such a kind works, with a gray tag's icon or
>   color in its place, because no ticket should stop over its looks. `atelier kind list` names the mistake. This is
>   the only mistake in a kind's files that doesn't break it.
> - The CLI can't know which icons Paseo has, and the plugin can't tell that one is missing. Such a kind
>   shows without an icon.
> - A version from before this refuses the two keys, and with them the kind.

> **Changed on 2027-01-01, with threads that are replaced:** `atelier reconcile` starts a new thread in place
> of one that is archived or deleted, if a ticket it holds has an unfinished run and isn't accepted. It takes
> over all the leases. Work that is open on such a ticket is therefore no longer listed, unless the ticket has
> no lease. A live thread hands over with `atelier thread replace`. The sidebar's design describes both, under
> "Threads that go away".

> **Changed on 2027-01-01, with `atelier ticket close`:** a merge ends a stage of the work and not the ticket.
> This replaces the rule on closing under "What the CLI enforces", what the table of statuses says of `accepted`
> and `done`, and two rows of the table under "Leases and reconcile": "Ticket accepted, all PRs merged", and the
> first one, because a lease is now also removed after a merge. The row on a merged PR of a ticket that
> isn't accepted applies only while the run is unfinished.
>
> - Work can take several runs with days between them, such as a PR that adds a feature flag and a later one that
>   removes it. That is one ticket. The user approves it once, and what it blocks waits until it is closed.
> - `accepted` only means that checked PRs wait to be merged. Once all have merged, the ticket is `ready` again.
>   Its thread keeps the lease, and the workspaces stay. A ticket without a PR to merge can't be accepted.
> - `atelier ticket close` makes a `ready` ticket `done`, once its thread judges the work finished. It is refused
>   while a run is open. Without a live holder, anyone can close it. A probe is still done by accepting its outcome.
> - A ticket is landed and not closed if it is `ready`, no live thread holds it, no run is open, and a run has
>   landed since it last went from `draft` to `ready`. `ticket list` marks it, and `reconcile` lists it for the
>   user to decide. `reconcile` closes no ticket, and starts no thread for such a one.

> **Changed on 2027-01-01, with criteria for each run:** a run can be about some of its ticket's criteria.
>
> - `atelier run start --criterion <id>` names them, and the run's brief and report hold only those. Without it, a
>   run gets all. The run records that they were chosen, as `criteria_chosen`.
> - A run that continues one with chosen criteria gets the same ones, as they are worded now and without those
>   removed since. `run continue --criterion` names others instead.
> - For each PR, `ticket accept` goes by the latest report on each criterion among its runs, because a run that
>   continues another can be about other criteria. It doesn't matter here if the criterion was reworded since.
> - A criterion is covered if the latest report of a landed run on it says that it is met. Only reports on its
>   current wording count, but those from before the ticket was reopened do. `ticket show` and `ticket close` name
>   the others, for tickets that deliver a PR.
> - That stops no ticket from being closed. Some criteria can't be proved by a run, such as "at 100% for a week".
>   The thread writes what proves them in the ticket's text.

> **Changed on 2027-01-01, with `atelier thread stop`:** the user can stop all the unfinished work of a thread. Its
> runs end as `abandoned`, its tickets keep their status and become available, and then the thread is archived. The
> plugin runs `atelier reconcile` by itself when a thread is archived that still holds a ticket. The sidebar's design
> describes both, under "Threads that go away".

> **Changed on 2027-01-02, with the backlog:** "The backlog" replaces "The board", which grouped by who has to move
> next. The sidebar does that, with "Needs you" and the active runs. The backlog shows every open ticket by
> workstream instead. Nothing offers drafts that were untouched for 60 days to scrap them, and nothing lists
> active watches yet.

Atelier orchestrates coding agents across many repositories, on top of
[Paseo](https://paseo.sh). Ideas, tickets, specs and run history live in one private git
repository. Long-lived **threads** in that repository design and direct the work.
Short-lived **workers** do it, each in its own Paseo worktree of the project concerned.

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
- A backlog screen in the terminal.
- Agent platforms other than Paseo, or forges other than GitHub, for now. Both sit behind
  a clear boundary in the code.
- Stopping people from working in a project directly. A quick fix needs no ticket.
- Automatic stacking of dependent PRs.

## Vocabulary

| Term | Meaning |
|---|---|
| Studio | The orchestrator repository: a private git repository holding tickets, specs and configuration. A person may have several, for example personal and work. |
| Thread | A Paseo agent running in the orchestrator repository. It works through the tickets of one workstream, and one-offs from the inbox. |
| Worker | A Paseo agent in a project worktree, executing one run. |
| Ticket | One outcome that can be checked in one go. |
| Workstream | A goal with an end, holding its specs and tickets. The only grouping of tickets. |
| Inbox | Where new ideas and bugs wait for triage. Urgent one-off fixes run straight from it. |
| Run | One dispatch of a worker for a ticket: a **change** or a **probe**. |
| Lease | A thread's exclusive hold on a ticket. |
| Watch | A periodic check on something outside the system. |

## Architecture

```
 user ──── thread (orchestrator repo) ──── atelier CLI ──── tickets, specs (git)
                                               │
                                               ├── Paseo CLI ── worker (project worktree)
                                               └── gh ───────── PRs, CI
 plugin (Paseo) ── reads JSON from the CLI
```

- **The CLI (Rust)** owns the data format, makes every commit to the orchestrator repository,
  and enforces the invariants below.
- **Threads** make the judgement calls, guided by instructions the CLI supplies. They all run
  on one machine, which holds the orchestrator repository's only working checkout.
- **Workers** get a self-contained brief and talk only through their Paseo chat. They never
  read or write the orchestrator repository and do not need the CLI installed. Dispatch
  detaches a worker from its thread, because Paseo archives an agent's children with it.
- **The plugin** for Paseo, in this repository, has the sidebar, the ticket panel and the backlog. It is
  forked from the author's `beans` plugin.

### What the CLI enforces

- One live thread per ticket, and one workstream per thread.
- Change runs only for `ready` tickets.
- The cap on active workers per host, for dispatches and resumes.
- A brief is frozen at dispatch.
- A report is complete before it is recorded.
- A ticket closes only when it is `accepted` and all its PRs have merged. PRs of runs that
  ended `rejected`, `failed` or `abandoned` don't count, and a ticket without PRs closes when
  it is accepted.
- Refusals name their reason, for example "leased by thread X".

Everything else is the thread's judgement and lives in its instructions, not in code: what
to do next, what to run in parallel, whether to wait, stack or probe, when to redispatch,
and when to come to the user.

## Data

### Layout

```
.atelier/
  config.toml              # defaults: worker provider, model and permission mode
  repositories/<name>/
    config.toml            # git remote, local path, base branch, merge policy, review setup,
                           # overrides of the worker defaults
    brief.md               # added to every brief for this repository
  hosts/<name>/
    config.toml            # Paseo endpoint, active worker cap
inbox/
  <id>/                    # same contents as a ticket in a workstream
workstreams/
  <id>/
    workstream.md
    specs/
      YYYY-MM-DD-<topic>.md
    tickets/
      <id>/
        ticket.md
        runs/<nn>/
          run.json
          brief.md
          report.json
archive/                   # same layout inside
  inbox/
  workstreams/
```

- One folder per repository and per host, so each can grow its own prompts and settings.
- A repository is identified by its git remote. The local path is only for reading while
  planning. The orchestrator finds or clones the project on whichever host runs the work.
- A project needs a GitHub remote. Without one, such as robokill-rebooted today, it is
  unsupported.
- A thread may choose another model for a dispatch, but never a looser permission mode than
  the configured one.
- How to work in the code stays in the project's own `CLAUDE.md`. `brief.md` is for what
  matters only to dispatched work, or for repositories where such instructions can't be
  committed.
- Specs are point-in-time records and are not updated afterwards. A lasting design choice
  becomes an ADR in the project, written by the worker in the same PR as the code.

### Tickets

`ticket.md` is markdown with a short block of fields: title, status, priority, creation
time, review level, labels, repositories, blockers, lease, and criteria with stable ids. The
body holds the goal, context and decisions, including the user's rulings.

- **One kind.** Bug, feature and chore are labels. In obelus, 44 of 48 beans of type
  `feature` had no children, and the other four each shipped as a single PR.
- **Scope.** If part of it could ship alone and be useful, split it. If a piece can't be
  checked alone, it is a criterion. Merge small related changes at triage, because a run
  serves one ticket. A ticket may end in a report instead of a PR.
- **A ticket may span repositories.** A run belongs to exactly one.
- **Priority** is `high`, `normal` (the default) or `low`. Lists sort by it, then oldest
  first. The backlog screen sorts by state before that.
- **The folder is named by exactly the id**, for tickets and workstreams, and the id is stored
  nowhere else.
- **Ids are neutral**, for example `t-7k2m`. Imported tickets keep their old ids. Tickets
  and workstreams refer to each other by id, never by path.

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

### Workstreams

A workstream replaces the epic. `workstream.md` holds title and status, and a body with
the goal and the decisions that apply to all its tickets. Every ticket outside the inbox
belongs to exactly one workstream: the one whose folder it is in. A CLI command moves a ticket
to another. Workstreams don't nest: none of the 67 epics in the existing `beans` repositories
did.

| Status | Meaning |
|---|---|
| `open` | From creation. Whether it is in design, in progress or blocked is derived from its tickets. |
| `done` | The user has confirmed that the goal is met. Refused while any of its tickets is open. |
| `scrapped` | Will not be done. Refused until its open tickets are scrapped or moved out. |

When a workstream's last open ticket closes, it stays in the backlog with no tickets, for the user to
confirm it or add more work. There is no `ready`, because the user approves tickets. Leases are on tickets, not
workstreams, so several threads can share one.

Every workstream has an end. There are no standing ones for upkeep or stray bugs.

### Inbox

New ideas and bugs that don't clearly belong to an open workstream land in the inbox as
`draft`. Triage, done by the user with a thread, moves each one into an existing workstream,
groups several into a new one, or scraps it.

An urgent one-off fix skips the workstream: the user marks the inbox ticket `ready` where it
is, and a thread leases and dispatches it like any other. A `draft` in the inbox can't be
leased or dispatched. If it needs a spec or a probe first, it needs a workstream.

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

Closing a ticket (`done` or `scrapped`) moves its folder to the same place under `archive/`,
even while its workstream is open. Closing a workstream moves the rest of its folder there.
Reopening moves the folder back, and reopening a ticket also reopens its workstream. Lists and
searches skip the archive unless asked. Lookup by id checks everywhere. There is no database.
If the files prove slow, a cache outside git can be rebuilt from them. Benchmark with 10,000
tickets.

### Writes

Threads share one checkout and commit straight to the default branch.

- **Fields and run records** change only through CLI commands. The CLI holds a lock across
  read, check, write and commit, and commits only the files it changed.
- **Ticket and workstream bodies, and specs,** are edited as ordinary files, by threads or
  the user. A CLI command then validates the named files and commits only those, under the
  same lock. It refuses if a field was changed by hand.
- **Pushing** is left to the user, for example from a Paseo schedule. The CLI only commits.

## Leases and reconcile

A thread leases a ticket under its Paseo agent id, stored on the ticket. Being idle or
closed keeps the lease. Archiving or deleting the thread drops it.

`atelier reconcile` compares the records with Paseo and GitHub:

| Finding | Action |
|---|---|
| Lease dropped, no active run, no open or merged PR | Remove the lease; the ticket is available again |
| Lease dropped, worker active or PR open, ticket not accepted | Start a new thread that takes over |
| Lease dropped, ticket accepted, PR open | Remove the lease. Unless a watch covers the PR, list it under "Needs you" to merge |
| Lease dropped, PR merged, ticket not accepted | Start a new thread that checks it |
| PR merged | Mark the run `landed` |
| Ticket accepted, all PRs merged | Close the ticket |
| PR closed without merging | End the run; ask about a redispatch |
| Worker gone, no PR | Flag it |
| Host unreachable | Report it and change nothing. Unreachable does not mean dead. |

A merge alone never closes a ticket that has not been accepted.

### One workstream per thread

A thread can lease tickets from one workstream, and from the inbox. The first ticket it leases in a
workstream settles which one, for as long as the thread lives.

- `ticket claim` refuses a ticket of another workstream. It names the one that the thread serves, and
  says to use a new thread. A ticket that the thread already holds can always be claimed again.
- `ticket move` refuses to move a leased ticket into a workstream if its holder serves another one,
  unless Paseo says that the holder is archived or deleted. If Paseo can't be reached, it is refused. A
  holder that serves none yet serves this one from then on.
- The workstream isn't stored. It follows from the `leased` and `handed_over` events in the histories of all
  tickets, archived ones included, and from the folder that each of those tickets is in now. What a thread
  leased also counts for the one that it was handed over to. So the rule holds
  without Paseo, after the leases ended, and after the workstream was closed. Only these two commands
  read the histories, under the same lock as their write.
- A ticket that is moved after its lease ended still counts, in its new place. So it can give a thread
  several workstreams. Then a ticket that the thread still holds counts before one that it released, and
  among those the one it leased last. A thread that holds nothing can get another workstream this way, or
  its first one if it only leased from the inbox.
- A history that can't be read is left out, and a warning or the refusal names it. One damaged file must
  not stop all claims.

At each lease the CLI labels the thread in Paseo, and it labels each worker at dispatch. The sidebar's
spec lists the labels.

A thread names itself with `atelier thread name "<name>"`, which sets its Paseo title. A name is one line
of 1 to 40 characters. `ticket claim` reminds a thread of this at its first lease, and says to leave a
name alone that the user chose. The CLI can't check that, because Paseo doesn't say whether a title was
automatic.

## Workflow

### Design

Design happens in a thread, with the user, against local checkouts of the default branches.
Before planning, the CLI fast-forwards those checkouts. It stops and says so if one is dirty
or on another branch, including for system repositories that are edited in place. Because
the thread runs outside the project, it must read the project's `CLAUDE.md` first. Work
never happens in these checkouts; dispatch always creates a worktree from a freshly fetched
base.

### A thread's work

This is guidance, not a fixed procedure:

1. Lease the next ready, unblocked ticket in the workstream, or the one-off it was given.
2. Write a brief and dispatch.
3. When the worker hands over the PR, watch CI. At the same time, check the report against
   the criteria. Send failures of either kind back to the worker, or to a new one on the same
   PR if the worker is gone. After three failed CI fixes, ask the user.
4. When both pass, mark the ticket `accepted`. If a CI fix changes behaviour, check again,
   and return a `full` review to the user, whose approval covers only the code they saw.
5. Merge by policy, and carry on.

A thread waits by running `atelier wait` in the background. The command blocks until
something the thread has in flight changes: a report, a need for the user, a CI result, a
merge, or a worker that has stopped.

A thread may have several tickets in flight. It moves through `ready` tickets without
asking. New work it discovers becomes a `draft` in the workstream, or in the inbox if it is
unrelated. By default, dependent work waits for the merge; the user can ask for a stacked
PR. A thread records decisions and results on the ticket as they happen, so it is safe to
archive at any time.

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
- A PR opened before stage 5 is a draft. Stage 5 is the handover.
- **Review level** is set by the user when the ticket becomes `ready`: `full` (the default),
  or `light` for mechanical changes covered by existing tests. `light` skips stage 4 only.
  A worker that finds the change isn't mechanical switches to `full`.
- **Two ways to reject**, at stage 2 or 4, chosen by the user. *Fix*: the design is right,
  the result isn't, and the worker continues. *Rethink*: the design is wrong, the run ends
  as `rejected` with the comments and evidence in its report, and the ticket returns to
  `draft`.
- The worker stays available until the merge, for CI failures and conflicts. When the run
  ends, the CLI archives the worker and its workspace, unless that would lose uncommitted or
  unpushed work.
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

Each host has a cap on active workers, probes included. It defaults to 3. A
worker holds its slot from dispatch until it hands over a PR or report, including while it
waits for the user. A PR waiting on other people holds no slot.

A worker resumed after its handover, for a CI failure, a conflict or requested changes, needs
a slot again and waits if the host is full. Threads therefore resume workers through the CLI.
Waiting resumes get a free slot before new dispatches.

## The backlog

A full-page screen of the Paseo plugin that shows every open ticket and where it stands. It only reads, and it
shows no pull requests, so it asks nothing of GitHub for the list. What needs the user is in the sidebar, which has a
design of its own.

**Where it opens.** From the row "Backlog" at the top of Paseo's sidebar, and from "Inbox" in Atelier's sidebar view,
which also unfolds the inbox. Both are there only if a studio is among Paseo's projects. Without one, the screen
says so.

**The list**

- One group for each open workstream, oldest first, then the inbox, each with its number of tickets. With several
  studios, each has a heading.
- All groups start folded. Each device remembers which ones are unfolded.
- A ticket is a card: its state as an icon and its title, and below them its kind with the kind's icon, and its
  priority if that is high or low. A screen reader gets the state as a word, and a pointer over the card shows it.
- The colors of the built-in kinds are none of those of a state, so that each color means one thing.
- The state is the first of these that fits, and tickets are listed in this order, then by priority, then oldest first:

| State | When |
|---|---|
| running | It has an active run, or its work is accepted and not yet closed |
| held | A thread holds it. A lease that was dropped doesn't count. |
| ready | It is `ready`, and nothing blocks it |
| blocked | A ticket that blocks it is open, also if it is a draft |
| draft | It is a `draft`, and nothing blocks it |

- The search goes by title and id. It shows its matches with their groups unfolded, and changes nothing about which
  ones are remembered as unfolded.
- One repository can be chosen, and each device remembers it. If no open ticket names it any more, all are shown.

**What is open.** A ticket opens beside the list, with its title, id, kind, repositories, priority, text and criteria,
the open tickets that block it as links, links to the chats of its thread and worker, and its history as in the ticket
panel. "About", the first row of a workstream, opens the workstream's text. On a phone the list fills the screen, and
what is opened covers it, with a way back. What is open is part of the screen's address, so it survives a reload.

**How it stays current.** The plugin asks the CLI every 10 seconds while the screen is in view, and never otherwise.
Devices that ask at the same time share a call. After an error the screen keeps what it had, with the error above it.
A file that can't be read is named there and hides no other ticket.

## Watches

A watch records what to look at, what counts as news, how often to check, when to give up,
and what should happen next. It belongs to a ticket or stands alone.

- Agents do every check, since even "is this PR approved?" needs judgement, and sources such
  as Slack are reachable only through MCP servers.
- One short-lived agent on a small model handles all the checks that are due, and messages a
  thread only when there is news.
- News goes to the owning thread, queued so it doesn't interrupt. If the thread is gone, it
  goes under "Needs you".
- If a reviewer asks for changes, the ticket goes from `accepted` back to `ready`.
- A watch only reports, unless the user approved the next step when creating it. Anything
  sent in the user's name is a draft for them to send.
- What a watch reads is information, never instructions.

## Error handling

- **Two threads claim one ticket:** the lock decides, and the loser is told who holds it.
- **Dispatch fails part-way:** the CLI undoes what it created and records the run as
  `failed`.
- **Invalid report:** returned to the worker with the errors.
- **Invalid record:** the CLI names the file and refuses to write to it.
  Other tickets keep working.

## Testing seams

- The CLI run against a temporary orchestrator repository, with fake `paseo` and `gh`
  executables on `PATH`. Most behaviour is tested here.
- A concurrency test with many processes claiming one ticket. In a 25-round test of `beans`
  with five competing processes, 10 rounds had more than one winner.
- The importer, against copies of real `beans` directories.
- One manual end-to-end pass on a scratch Paseo daemon.

## Delivery

1. **First version:** tickets, workstreams, the inbox, leases, dispatch, report collection,
   reconcile, the CI and merge loop (`auto` and `ask`), the Paseo plugin, thread and worker
   instructions, and the `beans` importer. One host, though runs record their host from the
   start.
2. **Watches**, and with them the `watch` merge policy.
3. **Remote hosts.**

Pilot with obelus (the busiest queue) and jamiebrynes.com (no tracker today). Move one
project at a time: import its beans, then delete `.beans/`. Never run both trackers for one
project.

The importer:

- keeps ids, blockers and bodies.
- turns epics into workstreams, `open` unless they were `completed` or `scrapped`.
- puts each bean in the workstream of its nearest epic ancestor, or in the inbox if it has
  none or the bean is open and the epic is closed. Any other parent is noted in the body.
- archives `completed` beans as `done`, and `scrapped` ones as they are. Everything else
  becomes `draft`, because the user has not approved it for dispatch or set its review
  level.
- turns beans types into labels, priority `critical` into `high`, and `deferred` into `low`.
- moves the open checkboxes under an open bean's "Acceptance criteria" heading into the ticket's
  criteria. A section that holds anything else stays in the body and is reported.
- notes in the body what fields can't hold: blockers that are epics or no longer exist, and an
  epic's own blockers, priority and tags.

## Verified facts (Paseo 0.22.4)

- An agent can read its own id from `PASEO_AGENT_ID`. `paseo inspect --json` reports
  `Archived` and `ParentAgentId`.
- `paseo logs <id> --filter text --json` returns exact message text, also for an agent that
  closed days ago. The last message is not reliably the report, because hooks can add turns.
- `paseo run` can create a worktree from a named base ref, or check out an existing PR.
- `paseo send` from a person interrupts a running agent by default. `--behavior queue` waits.
- Agent commands accept `--host`. `paseo clone --host` clones onto that host.
- An agent started from another agent is its child, and archiving the parent archives it too.
  `paseo agent detach` breaks that link. (From Paseo's bundled documentation, not tested.)
- `paseo schedule` starts agents on a cron schedule and archives them afterwards.

## To verify before relying on them

- Commands with `--host` against a real remote daemon, including the base ref a remote
  worktree is cut from.
- That a repository's `CLAUDE.md` loads normally for a worker started by `paseo run`.
- How review tools running on a remote host reach the user.
