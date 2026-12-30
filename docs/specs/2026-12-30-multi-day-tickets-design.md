# Tickets that last for days

Date: 2026-12-30
Supersedes: `docs/specs/2026-12-27-atelier-design.md`, where it says that a ticket closes when its PRs
have merged: the status table under "Tickets", the note on `atelier reconcile` at the top, and
"Leases and reconcile"

## Problem

Some work takes several steps with days between them. A feature flag rollout is the example: a PR adds
the flag, the user raises it from 5% to 50% to 100% in a flag tool, and a last PR removes it. The stages
aren't useful alone, so this is one ticket. Atelier can't hold it today:

- Merging the first PR closes the ticket.
- Between stages nobody is working, but nothing says that the ticket waits, until when, or for what.
- Every run gets all criteria, also those of other stages.

## Goals

- A ticket stays open until somebody decides that it is finished.
- A ticket can wait for a date without a thread, and any thread can pick it up afterwards.
- A run can cover part of a ticket's criteria.

**Not in this spec:** kinds of ticket (the next spec), waiting for PRs or people's reviews,
notifications, automatic checks of a condition, and runs that act outside the code. The user changes the
flags. Stages are not data either: the plan is prose in the ticket's body.

## Decisions

The user made these on 2026-12-30:

| Question | Decision |
|---|---|
| What closes a ticket? | An explicit command, for every ticket. Merging never does. The thread judges what comes next. |
| Who holds a ticket while it waits? | Nobody |
| Who checks when a wait is due? | A thread gathers the evidence and recommends. The user decides, and changes the flag. |
| What can a ticket wait for? | A date only |
| Where does a due wait show? | In the ticket list, in a command of its own, `ticket due`, and on the board once that exists |
| Which criteria does a run get? | Those named at the start; all of them if none are named |
| What if a thread is gone after the merge and before closing? | Reconcile lists the ticket, and the user decides |

## Closing

`atelier ticket close <id>` makes a `ready` ticket `done`. Like today's closing, it archives the ticket,
ends the lease and archives the workspaces.

- It is refused while a run is open, and while the ticket is `accepted`, because a PR still has to merge.
- It is refused if another live thread holds the ticket. If nobody holds it, the user can run it without
  a thread. This is the rule that `ticket scrap` has.
- It names each criterion that isn't covered, and closes anyway. `ticket show` names them too, so
  that a thread can look before it closes.

A criterion is **covered** if a landed run reported it as met, with the wording it has now. For
several such reports, the latest counts. Criteria that no run can prove, such as "at 100% for a week",
stay uncovered. The thread writes what proves them in the ticket's body.

What the other commands do now:

| Command | Before | Now |
|---|---|---|
| `ticket merge` | Closes the ticket once all PRs have merged | Returns it to `ready` once all have merged. The thread keeps it. The output names the three ways on: close it, start a run, or wait. |
| `ticket accept`, with a PR | `accepted` | The same |
| `ticket accept`, for a run without a PR | Closes the ticket, and the run never ends | Ends the run as `landed`. If no PR is pending, the ticket stays `ready`. |
| `ticket accept`, with no open run | Closes the ticket | Changes nothing, and points to `ticket close` |
| `ticket accept --outcome`, for a probe | Closes the ticket | The same. The outcome is what finishes a probe. |

So `accepted` only means that checked PRs wait to be merged. If some of them have merged and others
haven't, the ticket stays `accepted`. Running `merge` again once everything has landed is not an error.

The approval as `ready` and the review level hold for all stages. The user can change the level
between stages with `ticket ready --review`, as now.

Other tickets that this one blocks wait until it is closed.

## Waiting

```bash
atelier ticket wait <id> --until 2027-01-02 \
  --check "error rate stable at 5%" --next "raise to 50%"
```

- All three options are required. `--until` takes a date, meaning its start in the local timezone, or a
  time. A moment in the past is refused. `--check` and `--next` are one line each. Longer plans belong in
  the body.
- Only the thread that holds the ticket can record a wait. The ticket has to be `ready`, without an open
  run.
- It releases the lease and archives the ticket's workspaces. The checks are those of closing: work that
  isn't on GitHub, uncommitted changes or a busy worker keep a workspace, and the output says so.
  `atelier run clean` tries again for waiting tickets too. The next run gets a new worktree.

The wait is a field of the ticket, present only while there is one:

```yaml
wait:
  until: 2027-01-01T23:00:00Z
  check: error rate stable at 5%
  next: raise to 50%
```

**It ends** when a run starts, when another wait replaces it, or when the ticket is closed or scrapped.
Claiming the ticket doesn't end it. So if a thread claims a due ticket and is archived, the ticket is
still due, with its check and next step.

A waiting ticket can be claimed at any time, also before the date, for example to roll back.

**History:** `history.jsonl` gets an event when a wait is recorded and one when it ends, which says
what ended it. What the check found and what the user decided goes into the ticket's body, like the
outcomes of runs. No thread carries over from one stage to the next, so what isn't in the ticket is lost.

### When a wait is due

This is guidance for the thread, in the studio's `CLAUDE.md`, and nothing enforces it:

1. Find it with `atelier ticket due`, claim it, and read its body and its wait.
2. Gather the evidence for the check. Ask the user for what it can't reach.
3. Recommend one of three: go on, wait longer, or roll back. The user decides, and changes the flag.
4. Write the evidence and the decision in the body, then record the next wait, start a run, or close.

## Where it shows

`ticket list` has one note for each state, the first that applies:

| State | Note |
|---|---|
| A live thread holds it | `(in progress)`, as now |
| Its wait is due | `(due since 2027-01-02: error rate stable at 5%)` |
| Its wait isn't due yet | `(waiting until 2027-01-02)` |
| Landed and not closed, as defined below | `(merged, not closed)` |

`ticket show` prints the whole wait. The JSON of both has the wait and whether it is due. Due is worked
out from the clock when it is read, and never stored.

`atelier ticket due` lists only the tickets to pick up again: those whose wait is due and that no live
thread holds. The longest due comes first, each with its check and next step. With nothing due, it says
so. It has `--json` like the other lists.

The board isn't built. Once it is, due tickets are under "Needs
you", and tickets whose wait isn't due are under "Waiting on others". Until then the plugin doesn't change.

## Criteria of a run

`run start --criterion c1 --criterion c3` gives the run only those criteria. Its brief names only them,
and its report must answer exactly them. Without the option the run gets all, as now. An id that the
ticket doesn't have is refused.

The run records that its criteria were chosen. `run continue` then hands on the same ones, with their
current wording and without those since removed, unless `--criterion` names others. After a run that got
all criteria, it gives all current ones, as now.

## Reconcile

Reconcile no longer closes tickets. For an `accepted` ticket without a live thread whose PRs were all
merged at the accepted commits, it ends the runs as `landed`, returns the ticket to `ready` and removes
the lease.

It then lists the ticket as **landed and not closed**, which it does for every ticket where all of this
holds:

- it is `ready`, no live thread holds it, and it has no open run and no wait;
- a run has landed since the ticket last went from `draft` to `ready`.

The second condition keeps a reopened ticket, or one that went back to design, from being listed for its
old runs. It is worked out from the history, only for tickets that meet the first.

The user is offered two ways on: close the ticket, or have a new thread claim it. A ticket that waits is
not a finding, whether it is due or not.

## Errors and interruptions

- Recording a wait and closing are each one commit. Workspaces are archived after it. If that fails, the
  ticket still waits or is closed, and `run clean` finishes the job.
- If `merge` is interrupted after GitHub merged, the ticket is still `accepted`. Running it again records
  the merge.
- A start that fails has already ended the wait. The thread still holds the ticket, and either starts
  again or records a new wait.
- An older CLI can't read a ticket with a wait, or a run whose criteria were chosen, because unknown
  fields are refused. Every machine that uses the studio needs the new version before the first wait.

## Testing

The CLI tests in `crates/atelier-cli/tests/cli` run the real binary against a temporary studio with stand-ins
for `paseo` and `gh`. All of this can be tested there, and no new seam is needed. The most important cases:

- a ticket goes through a merge, a wait, a claim by another thread, a second merge and closing;
- `merge`, `accept` and reconcile never close a change;
- a thread that is archived after claiming a due ticket leaves it due;
- a reopened ticket isn't listed as landed and not closed.

Whether a wait is due is a comparison with a given time, so it can be tested in the domain without a clock.

## Rollout

Existing tickets need no migration. The studio's `CLAUDE.md` changes when the new version is installed,
not before: closing becomes a step of its own after the merge, and waiting is described. Until then,
threads work by the old rules with the old CLI.
