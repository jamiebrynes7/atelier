# Thread panel and ticket history: design

Date: 2026-12-28
Supersedes: docs/specs/2026-12-27-atelier-design.md, "Tickets" (that facts known to Paseo or GitHub
are never stored) and "Layout" (one more file per ticket)

Every ticket gets a recorded history of what happened to it. A panel beside a thread's chat shows
the tickets that thread holds and, for each, its history. The board shows the same history.

> **Changed on 2026-12-29, with `atelier wait`:**
>
> - Outside events have no separate key. Their kind, run and time identify them, which is why the time is
>   always the source's own. Only a deleted worker has no such time, so the first one noticed is kept.
> - Paseo also moves the time of an idle agent when its chat is opened or it is renamed. A worker that did
>   nothing since its recorded `worker_failed` or `worker_stopped` has therefore not stopped again. That
>   it was seen working is known only to the thread whose wait saw it, so `ticket history` can miss that
>   it worked in between.
> - A worker that was archived or deleted counts as `worker_stopped`.
> - PR events name the PR by its address, without a number of its own. CI events also have the PR and
>   the commit.
> - `atelier wait` also returns five events that are not recorded: a report with problems, a worker at a
>   permission prompt, a question that a worker asks in a prompt, the closing of such a prompt, and a
>   conflict.
> - It returns `request_closed`, and the closing of a prompt, only to a thread that it told of the opening.
>   If the worker has reported, failed or stopped by then, it returns only that. A request that replaces
>   an open one takes its place: it is returned as opened, or as closed if it is done by then.
> - `atelier ticket merge` records no `pr_merged`. Its `run_ended` with `landed` says it.
> - What was returned to a thread is stored in the studio's git directory, in a file for each thread, and is
>   never committed.

> **Changed on 2026-12-29, with `atelier run continue`:**
>
> - There is no "Worker resumed" event, because workers are not resumed. A new run goes on instead, and
>   its `run_started` has `continues`, the earlier run, and `because`: `ci`, `conflict`, `gap`, `user` or
>   `gone`. The attempt for CI is not recorded; count the `run_started` with `ci`. The panel can show
>   "Fixing CI" from that event.
> - The worker of a run that was continued is archived on purpose. That is not recorded as
>   `worker_stopped`.

## Problem

A thread with several tickets in flight gives no overview of them, short of asking it. What happened
to a ticket is spread over its run records, the worker's chat, GitHub and git history. The panel,
`atelier wait` and a replacement thread all need that story, and each would have to piece it together.

## Goals

- See what a thread has in flight, and where each ticket stands, beside its chat.
- See what happened to a ticket, in order, without opening the worker's chat.
- One structured record of a ticket's life that every part of Atelier reads.
- Little text, and no buttons.

## Non-goals

- Answering requests or changing tickets in the panel.
- An activity feed for the whole studio.
- Upcoming or finished tickets in the panel. The board has them.

## Ticket history

Each ticket folder holds `history.jsonl`: one JSON event per line, in the order they were recorded.
Only the CLI writes it, and only by appending. It moves with the ticket to the archive.

**History is not state.** An event says that something happened at a time, which stays true. Whether
CI passes, a PR is open or a worker runs is still looked up in GitHub or Paseo, and no rule in the
CLI is decided from the history.

Each event has a time, a kind, the run it belongs to if any, and the details of its kind. The time
is when it happened, according to its source, not when it was noticed. Readers sort by time. An
outside event also has a key from its source, such as the CI run's id, so it is recorded once
however many commands see it.

| Kind | Recorded by | Details |
|---|---|---|
| Created | The command that does it | |
| Imported | The command that does it | Repository |
| Status changed | The command that does it | From, to |
| Leased, released, handed over | The command that does it | Thread; for a handover, both threads |
| Run started | Dispatch | Kind of run, repository, host |
| Reported, answered | Collecting the report | Criteria met and in total |
| Worker resumed | Resuming it | Why: CI, a conflict, requested changes; the attempt for CI |
| Run ended | The command that does it | Outcome |
| Request opened, request closed | Seen from outside | What is asked, link |
| Worker failed, worker stopped | Seen from outside | |
| PR opened, merged, closed | Seen from outside | Number, link |
| CI passed, CI failed | Seen from outside | Link |

**Atelier's own events** are part of the commit that makes the change they describe.

**Outside events** are recorded when a thread sees them:

- `atelier wait` records each event it returns, before returning it. The thread doesn't have to
  remember to.
- `atelier reconcile` records what it finds, which covers tickets whose thread is gone.
- Each of these makes at most one commit per check, holding everything it found.
- Being recorded is separate from being delivered: an event that `reconcile` recorded first is still
  returned by the owning thread's next `wait`.
- The panel, the sidebar and the board never write. They show newer outside events live, and those
  look the same as recorded ones.

Tickets that existed before this change start with an empty history. Nothing is backfilled.

## Thread panel

A panel in the Atelier plugin, to the right of the chat. It follows the focused chat.

```
Epics and ids                          Epics and ids
* Parse epics                          * Parse epics
  Check the import screen                  . Started                   1h
* Keep blockers                            . PR 41 opened             35m
  Started                                  . Import screen checked    12m
* Map priorities                           o Reported, 2 of 3 met      2m
  CI passed                                    x Import summary is readable
                                                 Too long on a phone
                                               v Epics become workstreams
                                               v Closed epics are archived
                                       * Keep blockers
                                         Started
```

- **It is about one thread.** The heading is the thread's name. Below it is one row per ticket the
  thread holds, with the sidebar's dots.
- **Rows start closed**, with the ticket's latest event as a subtle subtitle. A ticket without a run
  says "Not started".
- **Clicking a row** opens its history in place, instead of the subtitle. Opening another closes the
  first. The panel remembers which ticket was open in each thread.
- **Order:** failed, then needing the user, then oldest first. Rows don't move while one is open.
- **A ticket leaves** the panel when the thread no longer holds it.
- **Right-click or long press** on a row offers "Open ticket", which opens the ticket's file.

### History in the panel

- The latest event is last. Its dot has the ticket's colour, and earlier ones are grey. Ages are on
  the right.
- It starts at the first run. Creating, leasing and changes of status before that are left out.
- With more than five events, the last four show, below a line such as "5 earlier events" that
  unfolds the rest.
- An earlier run is one event, such as "Run 1 rejected". Clicking it unfolds its report.
- A ticket with runs in several repositories names the repository on its events.

| Event | Reads | Click |
|---|---|---|
| Run started | "Started", or "Run 2 started", "Probe started" | Worker's chat |
| Request opened | What is asked, in yellow while it is open | Where to answer it |
| Request closed | What was asked, with "done" | Worker's chat |
| PR opened, merged, closed | "PR 41 opened" | The PR |
| CI passed, CI failed | "CI failed" | The CI run |
| Reported | "Reported, 2 of 3 met" | Unfolds the results |
| Answered | "Answered" | Unfolds the answer, recommendation and evidence |
| Worker resumed | "Fixing CI, attempt 2 of 3" | Worker's chat |
| Worker failed, worker stopped | "Worker failed", in red while it is the latest | Worker's chat |
| Handed over | "New thread took over" | Nothing |
| Status changed to `accepted` | "Ready to merge" | The PR |

The interface never shows the word "accepted", because it doesn't say who accepted what. The status
means that the thread has checked the report against the criteria and CI is green, so only the merge
is left. A ticket without a PR closes at that point and leaves the panel.

Results list unmet criteria first, in red with the reason, then met ones in grey. Clicking a met one
shows its evidence. Proposed follow-ups come last, if there are any.

### Beside other chats

| Focused chat | The panel shows |
|---|---|
| A thread | Its tickets |
| A thread that holds none | "No tickets in flight" |
| A worker | The history of its ticket, under the ticket's title, without the list |
| Any other agent | "Not an Atelier chat" |
| Something other than a chat | What it showed last |

## The board

Opening a ticket on the board shows its description and criteria, then the same history, from
creation. This replaces the separate run history there.

## Architecture

- **Core** owns the event type, appending under the existing lock, and reading. Every command that
  changes a ticket appends its event as part of that write, so there is one path for both.
- **The CLI** returns a ticket's history as JSON: recorded events merged with newer live ones, each
  marked as one or the other, with reports attached. The panel asks for the tickets of one thread;
  the board asks for one ticket.
- **The plugin** maps events to text and colours, and draws them with one component for the panel,
  the worker's view and the board.

A replacement thread's handover, defined in the sidebar's design, includes the history of each of its
tickets.

## Error handling

- **A line can't be read.** The rest is shown, with a line saying that an event is unreadable. The CLI
  refuses to append to that file and names it, as for other invalid records.
- **An unknown kind,** from a newer version: kept, and shown by its kind's name.
- **GitHub or Paseo is unreachable.** Recorded events are shown, with one line saying that newer ones
  may be missing.
- **The commit fails.** Nothing is appended, and `wait` keeps waiting and tries again. It never
  returns an event that isn't recorded.
- **The CLI is missing or fails.** The panel keeps what it showed last, below one line with the error.

## Testing seams

- **CLI, existing seam:** the binary against a temporary studio with fake `paseo` and `gh`. Covers an
  event for each command and outside change, one commit per check, no duplicates when `wait` and
  `reconcile` see the same event, delivery after another command recorded it, and unreadable lines.
- **Concurrency, existing seam:** many processes appending to one ticket lose and duplicate nothing.
- **Plugin, pure functions:** from events to rows, texts, colours, folding and order.
- **By hand, once:** the panel following focus on desktop and on a phone.

## To verify before relying on them

- That a plugin panel in Paseo's Explorer sees which chat is focused. Paseo's documentation says so.
- That Paseo gives the time of a message in a worker's chat, for request events.

## Delivery

Part of the first version. The history comes before the commands that would otherwise have to add it
later: leases, dispatch, reports, `wait` and reconcile. The panel comes after the sidebar, which
creates the plugin.
