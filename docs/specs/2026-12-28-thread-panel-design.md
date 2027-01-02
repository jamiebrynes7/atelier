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

> **Changed on 2026-12-31, with the panel:** "Thread panel", "Architecture" and "Error handling" describe it
> as built. New are how it opens, what it asks and how often, and how continued runs read.

> **Changed on 2027-01-01, with threads that are replaced:** the event of a handover is `handed_over`, with
> both threads as `from` and `to`. It stands in place of `released` and `leased`.

> **Changed on 2027-01-02, with finished tickets:** the panel also lists the tickets that the thread finished, which
> was a non-goal before. "Finished tickets" below describes them.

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
- Upcoming tickets in the panel, and the finished ones of a workstream or the whole studio. The board has them.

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

A panel in the Atelier plugin, named "Tickets", to the right of the chat. It follows the focused chat.

**It opens by itself, without taking over.** The first time the user opens the chat of a thread or worker in
a workspace, the panel is added there as a tab of Paseo's Explorer, in the background. A hidden Explorer
stays hidden, and the tab that it shows stays in front. Each device remembers the 500 newest workspaces where
this was done, so a panel that the user closed stays closed. Paseo's own list of panels opens it again.
Threads and workers are known by their labels, and a host without a studio has no panel.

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
  says "Not started". While its history is first read, the subtitle is "…", and
  "Can't be read" if that fails.
- **Clicking a row** opens its history in place, instead of the subtitle. Opening another closes the
  first. Each device remembers which ticket was open in each of the 500 newest threads.
- **A ticket's dot** is that of its active run in the sidebar, the most urgent one if there are several, and
  grey without a run.
- **If a run needs the user,** the subtitle is the text that the sidebar shows under "Needs you". That can be a
  question in a prompt, which the history doesn't have. An open ticket shows it as its last event, unless the
  history says the same already.
- **Order:** failed, then needing the user, then oldest first. Rows don't move while one is open.
- **A ticket leaves** the list when the thread no longer holds it. If the thread closed it, it is then under
  "Finished".
- **Right-click or long press** on a row opens the ticket's file in Paseo, also from a worker's workspace. It is
  the only action, so there is no menu. A long press opens it on release, unless
  the finger moved: a sheet that appears under the finger would take the release as a tap.

### Finished tickets

```
Epics and ids                          Epics and ids
No tickets in flight                   No tickets in flight

                                       v Finished                     20
                                         . Update the importer         12h
                                         . Archive threads safely      12h
                                             . Started                 14h
                                             . PR 43 opened            12h
                                             . PR 43 merged            12h
                                         . An idea that was dropped     2d
> Finished                     20          Scrapped
```

- **Which tickets:** those that the thread held when they were closed, as done or scrapped, and that are still closed. If
  a ticket was closed more than once, the last closing counts. One that the thread released before, or that was
  reopened, isn't there. Neither is one that no thread held, such as most imported ones. A ticket that is reopened
  while the panel is in view leaves the list when the panel next asks.
- **After a handover,** the new thread starts without the old one's finished tickets. They stay with the old thread,
  whose chat can still be opened.
- **"Finished" with its count is at the lower edge of the panel,** however many tickets are in flight. Without
  finished tickets it isn't there.
- **Unfolded, it grows upwards from there.** The row stays in sight, and each of the two lists scrolls by itself. The
  tickets in flight keep the room that they need, up to half of the height.
- **Order and look:** the last one closed first, with its age on the right and a grey dot. There is no subtitle, except
  "Scrapped" for a scrapped ticket, which also stays while the ticket is open.
- **A click, a right-click and a long press** do what they do in the list above. One ticket at most is open across
  both lists.
- **It starts folded** each time the panel turns to the thread, and unfolds if the ticket that was left open is in it.
  So a ticket whose history is open when its thread closes it stays open. Whether it was folded isn't remembered.

### History in the panel

- The latest event is last. Its dot has the ticket's colour, and earlier ones are grey. Ages are on
  the right.
- It starts at the first run. Creating, leasing and changes of status before that are left out.
- With more than five events, the last four show, below a line such as "5 earlier events" that
  unfolds the rest.
- A run that ended before a new one started is one event, such as "Run 1 rejected". Clicking it unfolds its
  report.
- **A run that was continued isn't folded away.** Its events and those of the run that continues it are one
  story, which ends and folds as one, under the number of its last run.
- A ticket with runs in several repositories names the repository on its events.

| Event | Reads | Click |
|---|---|---|
| Run started | "Started", or "Run 2 started", "Probe started" | Worker's chat |
| Request opened | What is asked, in yellow while it is open | Where to answer it |
| Request closed | What was asked, then ", done" | Worker's chat |
| PR opened, merged, closed | "PR 41 opened" | The PR |
| CI passed, CI failed | "CI failed" | The CI run |
| Reported | "Reported, 2 of 3 met" | Unfolds the results |
| Answered | "Answered" | Unfolds the answer, recommendation and evidence |
| Run started that continues another | "Fixing CI", "Resolving a conflict", "Closing a gap", "Making your changes" or "New worker", for `ci`, `conflict`, `gap`, `user` and `gone` | Worker's chat |
| Run ended | "PR 41 merged" for `landed`, unless the PR's own event says it. Nothing for `answered`. Else "Run 1 rejected", "failed" or "abandoned". | The PR, or unfolds its report |
| Worker failed, worker stopped | "Worker failed" or "Worker stopped", in red while it is the latest row | Worker's chat |
| Handed over | "New thread took over" | Nothing |
| Status changed to `accepted` | "Ready to merge", unless the ticket closed with it, as in old histories, or a later run replaced the work | The PR, if there is only one |

The interface never shows the word "accepted", because it doesn't say who accepted what. The status
means that the thread has checked the report against the criteria and CI is green, so only the merge
is left. After the merge the ticket stays in the panel until its thread closes it.

Other events aren't shown. If a run reported more than once, only its latest report unfolds.

Results list unmet criteria first, in red with the reason, then met ones in grey. Clicking a met one
shows its evidence. Proposed follow-ups come last, if there are any, and a click shows why not now.

### Beside other chats

| Focused chat | The panel shows |
|---|---|
| A thread, also an archived one | Its tickets, and those it finished |
| A thread that holds none | "No tickets in flight" |
| A worker | The history of its ticket, under the ticket's title, without the list |
| Any other agent, or one whose studio is on another host | "Not an Atelier chat" |
| An agent that can't be placed, because a studio's tickets couldn't be read | Only the error |
| Something other than a chat | What it showed last |

The panel remembers the last chat for its tab, so this also holds after a reload.

### What it asks, and how often

| Question | Command | Asked |
|---|---|---|
| Which tickets a thread holds, and their active runs | `atelier overview` | Every 3 seconds, shared with the sidebar |
| What happened to a ticket | `atelier ticket history <id>` | When it comes into view, every 30 seconds, and at once when its runs, or their workers' notes or state in Paseo, change |
| Which tickets a thread finished | `atelier thread finished <thread>`, in each studio | When the panel comes into view on the thread, and when its tickets in flight change. If the command fails, every 30 seconds until it works |
| What happened to a finished ticket | `atelier ticket history <id>` | When it is opened, or comes into view again while it is open. If the command fails, every 30 seconds until it works |
| A run's results | `atelier run show <run>` | When they are unfolded, once for each report |
| The ticket's file | `atelier ticket show <id>` | When it is opened |

- **Only while the panel can be seen:** not in a hidden Explorer, behind another tab, or in a workspace that
  isn't on screen.
- **Never the same ticket twice at a time.** The plugin's server half sees to that for all devices: whoever
  asks while a call runs shares the next one.
- **A report shows once the CLI has saved it,** which the thread's `atelier wait` does within its next check.
  Everything else shows without being recorded first.

## The board

Opening a ticket on the board shows its description and criteria, then the same history, from
creation. This replaces the separate run history there.

## Architecture

- **Core** owns the event type, appending under the existing lock, and reading. Every command that
  changes a ticket appends its event as part of that write, so there is one path for both.
- **The CLI** returns a ticket's history as JSON: recorded events merged with newer live ones, each
  marked as one or the other. A report is asked for by itself. What the plugin relies on in these answers is
  in `plugin/contract.json`.
- **What a thread finished is worked out from the histories** in the archive, and not stored: closing a held ticket
  records `status_changed` to `done` or `scrapped`, and then `released` with the thread. `atelier thread finished` is
  a command of its own, because `atelier overview` is asked every 3 seconds and the archive only grows.
- **The plugin** maps events to text and colours, and draws them with one component for the panel,
  the worker's view and the board. That component and the one for a run's results know nothing of the panel.

A replacement thread's handover, defined in the sidebar's design, includes the history of each of its
tickets.

## Error handling

- **A line can't be read.** The rest is shown, with a line saying that an event is unreadable. The CLI
  refuses to append to that file and names it, as for other invalid records.
- **An unknown kind,** from a newer version: kept, and shown by its kind's name. If the CLI
  knows a cause or an outcome that the plugin doesn't, the run reads "Continued" or "Run 1 ended".
- **GitHub or Paseo is unreachable.** Recorded events are shown, with one line saying that newer ones
  may be missing.
- **The commit fails.** Nothing is appended, and `wait` keeps waiting and tries again. It never
  returns an event that isn't recorded.
- **The CLI is missing or fails.** The panel keeps what it showed last, below one line with the error. If only
  one ticket's history fails, the line is in that ticket, also while it is closed.
- **A finished ticket or its history can't be read.** The others are listed, and a line under "Finished" names the
  file, also while the section is folded or has nothing else. It is named only beside a thread that the readable part
  of its history mentions, or beside every thread if nothing can be read from it. If the command fails, the section
  keeps what it showed, with the error.

## Testing seams

- **CLI, existing seam:** the binary against a temporary studio with fake `paseo` and `gh`. Covers an
  event for each command and outside change, one commit per check, no duplicates when `wait` and
  `reconcile` see the same event, delivery after another command recorded it, and unreadable lines.
- **Concurrency, existing seam:** many processes appending to one ticket lose and duplicate nothing.
- **Plugin, pure functions:** from events to rows, texts, colours, folding and order.
- **By hand, once:** the panel following focus on desktop and on a phone.

## Verified facts (Paseo 0.23.0)

- A panel in the Explorer sees which chat is focused, on desktop and at phone width, and the Explorer never
  takes the focus. A file that a phone shows over the workspace does.
- `open` with `intent: "background"` adds a tab to the Explorer without showing it or bringing it to the front.
- A panel stays mounted behind another tab of the Explorer. Whether it can be seen is in the layout: the
  Explorer is visible, and the panel is its active tab.
- `paseo/file` opens an absolute path outside the workspace.
- `openAgent` opens the chat of an archived agent, and hides the Explorer on a phone.
- A chat footer item can draw nothing, and is mounted for the chat on screen.

## Delivery

Part of the first version. The history comes before the commands that would otherwise have to add it
later: leases, dispatch, reports, `wait` and reconcile. The panel comes after the sidebar, which
creates the plugin.
