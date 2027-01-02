# Atelier sidebar: design

Date: 2026-12-28
Supersedes: docs/specs/2026-12-27-atelier-design.md, "Leases and
reconcile" (the row for a dropped lease with an active worker or open PR)

A Paseo sidebar view that shows which agents need the user, and which workstream each agent belongs
to. It is part of the Atelier Paseo plugin, together with the backlog.

> **Changed on 2027-01-02, with the backlog:** the screen that this design called the board is the backlog, which
> the overall design describes. "Inbox" opens it with the inbox unfolded.

## Problem

With all threads in one Paseo workspace, Paseo's own sidebar shows that some agent is waiting, but
not which one, what it wants, or which workstream it serves. Agents that finish stay unread, so the
app's badge only grows. Atelier would make this worse: it detaches workers from their threads, and
Paseo marks detached agents unread, unlike child agents.

## Goals

- See what needs the user, and open it, without opening chats to look.
- See which threads serve which workstream, and which runs belong to which thread.
- Make the app's badge mean "needs me", as far as Atelier's agents are concerned.
- Replace Paseo's sidebar completely, so the user never has to switch back.
- Keep text and controls to a minimum.

## Non-goals

- Editing tickets.
- The run panel, which gets its own design (`atelier-1176`).
- Changing Paseo's notifications.

## Layout

```
Needs you
  * Pick an id format
    Importer
  * Check the import screen
    Importer

Importer
  * Epics and ids              2 v
      * Parse epics
        t-8n2f {} atelier [] macbook
      * Keep blockers
        t-fs93 {} obelus [] macbook
  * Priorities                 1 >

Billing export
  o CSV export                 1 v
      * Page breaks
        t-4p6r {} site [] mini
-----------------------------------
Inbox                            4
Other agents                   2 >
```

| Part | Shows | Click |
|---|---|---|
| Needs you | One row per agent that needs the user: what is asked, with the workstream, or "Inbox", as a subtle subtitle. Errors first, then the longest waiting. Hidden when empty. | Opens the agent's chat |
| Workstream | A heading, for each workstream with a live thread or an active run | Nothing |
| Thread | Its Paseo title, and its number of active runs if it has any | Name: opens its chat. Count: expands its runs. |
| Run | The ticket's title, with the ticket's id, the repository and the host as a subtitle | Opens the worker's chat |
| Inbox | The number of drafts to triage, then the threads whose place is the inbox | Opens the backlog, with the inbox unfolded |
| Other agents | Collapsed. Every agent that has no other place. | Expands |

- A workstream can have several threads, and a thread serves one workstream. A thread names itself with
  `atelier thread name`, and is reminded of that at its first lease. The name is the Paseo title, so
  renaming it in Paseo is enough.
- Workstreams, and the threads in them, are listed oldest first, so rows don't move as states change.
- Threads start collapsed. Which ones are expanded is remembered on each device.
- A workstream without live threads or active runs appears only in the backlog. A closed one stays until
  its last thread is archived.
- An agent is live if Paseo lists it and it isn't archived. Workstreams go by when they were created,
  and threads by when Paseo created the agent.
- What is nested has a faint vertical line down from its parent, as in Paseo's file tree: the runs of a
  thread, the threads under "Inbox", and the agents under "Other agents".
- A run's subtitle looks like the second line of a workspace in Paseo's sidebar: the ticket's id, a small
  folder icon (`{}` above) with the repository, and a small laptop icon (`[]`) with the host's name. Its
  dot is level with the title.
- Finished threads are never hidden. They stay where they are until the user archives them.
- Actions are in a menu, which "The context menu" describes.
- With more than one studio, each gets a heading above its workstreams. With one, there is none.
- A row at the top of Paseo's sidebar opens the backlog, which is a full-page screen instead of a workspace tab.
- "Needs you" lists only what an agent is blocked on, or work that has stopped. Drafts to triage and
  workstreams to confirm are in the backlog.

### Where an agent is listed

A thread is placed by the first of these that applies:

1. It holds a workstream ticket: under that workstream.
2. It has an `atelier.workstream` label: under that one.
3. It holds an inbox ticket, or has the `atelier.studio` label: under Inbox.
4. Otherwise: under "Other agents".

- A thread without a Paseo title has that of a ticket it holds.
- A run is listed under the thread that holds its ticket now, also when the ticket belongs somewhere
  else. If nobody holds it, or the thread is gone, the run is directly under its ticket's workstream, or
  under Inbox.
- The worker of an active run appears only as that run. One without an active run, for example because it
  was replaced, is under "Other agents". So no agent ever disappears from the sidebar.
- A run whose worker Paseo doesn't list, because the agent is gone or its host is offline, is marked
  "unreachable". A run that is still being dispatched is marked "starting". Both have a grey dot,
  and neither opens anything.
- A label that names a workstream which the query doesn't know counts as no label, unless this device
  remembers its title. Such a workstream exists, but its file or folder can't be read now.
- With several studios, the rules go over all of them, and the one that the agent's `atelier.studio` label
  names goes first. A workstream label counts only in that studio. Without a studio label, it counts in the
  studio that has the workstream.

### The context menu

Right-click opens it, or press and hold on a phone. Escape or a tap beside it closes it. An entry runs at once,
apart from "Stop the work...", which asks first.

| On | Entries |
|---|---|
| A thread without unfinished runs | "Archive", or "Interrupt and archive" while it is in a turn |
| A thread with unfinished runs | "Hand over", "Stop the work..." |
| A workstream's heading, and "Inbox" | "Archive 3 finished threads", or a grey "No finished threads" |
| A row "<ticket> has no thread" | "Start a new thread" |

- A run is unfinished if the query lists it and its ticket isn't accepted. "Who needs the user" says what
  finished means.
- While a thread is handed over or stopped, or a new one is started for a ticket, the menu says so and offers
  nothing else. It does the same while the studio hasn't answered, because only that says what is unfinished.
- A thread can hold tickets of two studios. The menu is then about the unfinished runs in one of them. Those in the
  other get a new thread once this one is archived.
- Rows under "Other agents", and runs, have no menu. Nor has the ticket panel.
- What an entry does is under "Threads that go away".

### Dots

| Dot | Thread | Run |
|---|---|---|
| Red | Its agent failed | Its worker failed |
| Yellow | It needs the user | Its worker needs the user |
| Blue | Running | Running |
| Green | | Its ticket is accepted and waiting to merge |
| Hollow | Idle, with something in flight | Idle, and handed over or with something in flight |
| Grey | Finished, or none of the above | None of the above |

The first match in this order counts, apart from a finished thread: that is grey also with background work.
So once a studio has answered, red and yellow are exactly its agents with a row in "Needs you". An open
request makes a dot yellow also while its worker runs. "Who needs the user" says what failed, in flight and
finished mean.

The agents under "Other agents" have the dots of Paseo's own sidebar instead: yellow for an open question or
permission, green for a finished turn, blue also for background work, and none when idle.

A thread's dot is about the thread alone. Its count turns yellow when one of its runs needs the
user, and red when one failed, so a collapsed thread still shows it.

## Who needs the user

A thread, or the worker of an active run, needs the user when one of these holds. The first match gives the
row its text, apart from a failure:

| Signal | Applies to | Text | Clears when |
|---|---|---|---|
| Paseo calls the agent failed | Both | The open question or request, if there is one, else "<name> failed" | It runs again |
| A pending permission or question in Paseo | Both | The question, or what is to be allowed | It is answered |
| An open request, as the plugin noted it | Workers | What the request asks | Closed, replaced or reported |
| The last turn's final `set_status` call has `needs_user` | Threads | The value of `needs_user` | The thread's next turn starts |
| It is idle for 30 seconds, with none of the above, nothing in flight, and not finished | Both | "Stopped without a request" | It runs again |

- **Failures are never hidden.** An agent that Paseo calls failed always has a red dot, and a row once its
  studio has answered, also when the row shows its question, and also after the user has opened its chat.
- **A permission** says what is to be allowed, such as "Allow: touch made.txt". With several open questions,
  the row shows the first.
- **`needs_user` is an optional field of `set_status`**, saying what the user has to do or decide,
  in at most 60 characters. `waiting_on` is then only for other things, such as CI. A call can set
  one of `needs_user`, `waiting_on` and `archivable`. Atelier reads fields only and never interprets
  their text, so a `waiting_on` that mentions the user doesn't count.
- **In flight** means an active run that the thread holds, background work, a running subagent of the
  agent's own, or a last status with `waiting_on`. For a worker, it also means that it has handed over: the
  plugin has accepted its `atelier_report`, or the CLI has saved one. An agent that waits for something that
  never comes gets no row.
- **Finished** means that a thread's last status has `archivable` and it holds no lease. It has a grey dot
  and no row. A thread that says so while holding a ticket has stopped without a request.
- **Idle** includes an agent that is `closed`, as all are after a restart of Paseo's daemon. A turn that the
  restart cut off counts as ended, and the subagents of a closed agent as gone.
- **An agent without a noted turn**, such as any from before the plugin was updated, gets no "Stopped" row
  until it has ended one. A noted status that the app can't read, because a newer plugin stored it, counts as
  none.
- Agents under "Other agents" get no row, nor does a run that is starting or unreachable. A row goes away
  when Paseo no longer lists its agent.
- **"<ticket> has no thread"** is a row about a run and not about an agent: an unfinished run whose ticket nobody
  holds, or whose thread Paseo doesn't list, for a minute since the app first saw it. A click opens the worker's
  chat, if Paseo lists it. If the worker itself needs the user, that row is there as well. A thread on a host that
  the app isn't connected to may still be there, so it gives no row, and the minute starts again once the host is back.
- A request waits since it was made, and a question or permission since the app first saw it, which after a
  reload is its agent's last activity, because Paseo gives no time for it. Everything else waits since the
  agent's last turn ended.
- A studio has no rows until its query has answered once, because only that says which runs are active. Until
  then its dots, also red and yellow ones, do without its leases and stages. If the query fails, the rows do
  too, so a failure still shows.
- The tools recognised in a thread's chat are a list in the plugin, so another one can be added
  without changing the rest. Nothing requires `set_status`: without it, an idle thread shows as
  stopped, and the user archives it by hand.

### What the plugin notes

The plugin of each host notes these in the Paseo metadata of its own agents, and the sidebar reads them from
all hosts that the app is connected to:

| Key | Holds | Written |
|---|---|---|
| `atelier.request` | What the worker's open request asks, and since when | When `atelier_request` is accepted. Removed by `atelier_request_done` and `atelier_report`. |
| `atelier.report` | When the worker handed over | When `atelier_report` is accepted |
| `atelier.turn` | That a turn has started. Once it has ended: when, whether a subagent still ran, and which of `needs_user`, `waiting_on` and `archivable` its last valid `set_status` call had | At the start and the end of each turn |

- A refused call changes nothing. If a note can't be stored, the call is accepted all the same, because the
  CLI reads requests and reports from the chat, and the plugin's log says why.
- The end of a turn isn't noted once a newer one has started.
- Every agent's turns are noted, apart from Paseo's hidden helpers, because an agent can become a thread at
  any time and a label can be missing.

## Unread agents

Paseo marks an agent unread each time it ends a turn. When an Atelier thread or worker ends one and doesn't
need the user, the plugin of its host clears that mark, also while the agent has something in flight. What
needs the user is what the table above says, by the same code as in the sidebar.

- **Whose mark:** that of agents with `atelier.run`, which are workers, and of others with `atelier.studio` or
  `atelier.workstream`, which are threads. No other agent is ever touched.
- **An agent that will show as "Stopped without a request"** needs the user from the end of its turn, so its
  mark stays without the 30 seconds.
- **It is decided once, at the end of the turn.** What changes later, such as a thread's last run ending, moves
  the agent in the sidebar only, until its next turn ends.
- **A worker** is judged by its notes and Paseo's data alone, so it also works on a host without a studio. The
  note about its report says that it has handed over.
- **A thread's** leases and active runs come from the query, asked once for each studio, and only if the answer
  depends on them: the studio of its label, and those among the host's projects.
- **When in doubt, the mark stays:** after a failed turn, and if the turn, the subagents or a studio can't be
  read. A mark too many is better than a missed request. Once a newer turn has started, nothing is cleared.
- **This brings more notifications.** Paseo notifies once per unread finish. After the mark is cleared, the next
  finish of an agent that wakes up by itself, for example when its background work ends, notifies again. A
  plugin can't hold that back. This fixes the badge, not the notifications.

## Threads that go away

Every active run should have a thread. Workers outlive their thread by design, so archiving a thread
never kills work.

- **Archive**, in the sidebar, is only for threads without unfinished runs. Tickets that such a thread still
  holds become available by the reconcile that follows. Archiving all finished threads does the same for each.
- **Hand over** runs `atelier thread replace <id>`. A notice says that it has started, and another says why if it
  failed. The open chat stays as it is.
- **Stop the work** lists the unfinished runs, and asks. Then it runs `atelier thread stop <id>`, described below,
  and says which workers were kept and why, and which pull requests stay open. With nothing to say, it closes.
- **Start a new thread** runs `atelier reconcile`. A notice says why if none was started. A ticket that nobody
  holds has no old thread to replace, so there it says that a thread has to claim it.
- **Archiving a workspace.** The plugin warns if it holds a thread with unfinished runs, or the worker of an
  unfinished run that has not reported. Paseo blocks the archive until the user confirms. Archiving by Atelier's own
  commands isn't held up. A studio that can't be asked gives no warning, and the plugin's log says why.
- **Archiving any other way.** Paseo has no way to stop an agent from being archived, only to hear of it
  afterwards. The plugin then runs `atelier reconcile` in each studio where the thread still holds a ticket, and
  that starts a replacement if one is needed. After a handover there is none to hold, and after a stop at most tickets
  without unfinished runs, which reconcile frees. It runs once at a time for each studio, and once more if another
  thread was archived meanwhile. Leases decide, and not labels, because a thread can lack its label or hold tickets of
  another studio as well.
- **Deleting a thread** is something that Paseo tells no plugin about. The replacement comes with the next reconcile,
  and the row "<ticket> has no thread" offers to run it.

Starting and stopping agents can take minutes, so the plugin gives these commands 15, and the app asks for the
outcome instead of waiting for one answer.

### Stopping a thread's work

`atelier thread stop` does this for each unfinished run of the tickets that the thread holds:

1. It interrupts the worker. A report that was made and not collected is saved first. If it can't be read, that is
   said and stops nothing.
2. It ends the run as `abandoned`, with the reason that the user stopped the thread's work, and with it the runs that
   it continued.

Then it archives the workers and their workspaces by the rules for the workspaces of closed tickets. They are kept, and
named, if uncommitted or unpushed work would be lost. Only after that the leases of these tickets end. The tickets keep
their status.

- An open pull request is left alone, and named. Accepted tickets aren't touched.
- The thread is archived last. A worker that is gone already is no obstacle.
- If a run can't be stopped, for example because it is still starting, the others are stopped all the same. The
  thread isn't archived and keeps the leases of what is left. The command says why, and another try carries on.
- If the command is cut off, the thread still holds the tickets that it was working on. Another try finds the runs that
  were ended since the thread got them, and still archives and names their workers. The sidebar offers that only while
  a run is unfinished or the dialog is open. After that "Archive" frees the tickets, and the workers that are left go
  when their ticket closes.
- It takes the same lock as `atelier thread replace`, so the two can't work on one thread at once. While either has it,
  the thread can't start or continue a run, which would otherwise outlive it.

### Replacing a thread

| Situation | What happens |
|---|---|
| Archived or deleted, and a ticket it holds has an unfinished run and isn't accepted | `atelier reconcile` starts a replacement, which takes over all the thread's leases |
| Gone, and all that is left is accepted work waiting for its merge | It is listed as a finding |
| Gone, and nothing in flight | The lease is removed |
| Live, and it hands over | It runs `atelier thread replace --note <file>` |
| Paseo can't be reached | Nothing is replaced |

- A run is unfinished as in `atelier overview`: it has not ended, and no other run continues it. So a worker
  that died, a closed PR and an answer that wasn't collected count too. A run without a worker doesn't count
  yet: its start is still going, or was interrupted and is corrected first.
- While a run of the thread is still starting, the thread isn't replaced, because the worker would name the
  old one. The next reconcile, or the next try of the command, does it. An interrupted start may have left a
  worker that nothing records, so the first message says how to find it.
- If a ticket or its runs can't be read and no other ticket needs a thread, nobody knows whether one is
  needed. Then the thread isn't replaced, its leases stay, and reconcile says why.
- Reconcile first ends interrupted starts, and returns accepted tickets to `ready` whose PRs were merged as
  accepted. What is left decides. A lease is removed only if its thread isn't replaced. A ticket that was merged
  and not closed is no reason for a replacement. Without one, it is listed for the user to decide.
- What can't be checked about a ticket, for example on GitHub, doesn't prevent the replacement. Doubt about
  whether the thread is gone does.
- A run without a lease on its ticket has no old thread, so it stays a finding.
- `atelier thread replace` replaces the calling thread, or the one whose id is given, with or without a
  note and a ticket. A thread that is gone can be named only while it still holds a ticket. "Hand over" in
  the sidebar uses the same command. A live thread that holds no ticket here and whose label names another
  studio is refused.
- A ticket whose file can't be read can't change hands. A live thread has to repair it first. If the thread is
  gone, the others move, and the first message names this one.

The new thread:

- has the title, provider, model, thinking level and permission mode of the old one, and runs in its
  workspace. If that was archived, it gets a new local workspace on the studio. Paseo knows nothing of a
  deleted thread, so its title is that of the workstream, or of the ticket if that is in the inbox, and the
  studio's `[worker]` settings apply. Paseo shows an unknown thinking level as `auto`, which isn't passed on.
- gets the thread labels, and `atelier.thread` on the workers of unfinished runs names it. A label that can't
  be set is a warning.
- is never a child of the agent that ran the command, because Paseo archives children with their parent.
- serves the workstream of the old thread as soon as it holds the leases. Without a ticket it gets the label,
  but is bound to that workstream only once it claims a ticket of it.

Its first message names files instead of copying them: what happened to the old thread, the workstream, each
ticket with its text, history and runs, each unfinished run with its brief, worker, PR and open request, the
note, and the last 10 messages of the old thread, long ones shortened and an earlier handover only mentioned. Then it says to check that the tickets
are its own and to stop if they aren't, to check each run before acting, to start `atelier wait` again, and to
carry on without waiting for the user. The ticket files are authoritative; the messages are context. An
approval of a merge counts only if a ticket or the note has it. If the messages can't be read, it says so.

How it stays safe:

- A lock for the old thread is held from before the new one starts until the leases have moved and, for a
  live thread, the old one is archived. Starting an agent can take minutes, so the studio's own lock isn't
  held for that. Once it has the lock, the command checks again that the thread is still to be replaced. If
  another command has the lock, reconcile leaves the thread alone and says so, which is no error.
- A ticket whose files have uncommitted changes can't change hands, so that is checked before anything is
  started.
- All leases move in one commit, with the event `handed_over` in each ticket's history.
- If the new thread can't be started, or the leases can't be moved, also because they changed meanwhile, they
  stay as they are. What was started is archived, and the reason is reported, also if Paseo's answer leaves
  open whether an agent was started.
- If the command is killed in between, a thread without tickets is left over. It stops at its first
  instruction, and the next reconcile starts another.
- A live thread is archived as the very last step, in one call to Paseo, because the command may run inside
  it. If that fails, it is a warning.

If a replacement can't be started, the run is listed directly under its workstream, and after a minute "Needs
you" says "<ticket> has no thread".

## Architecture

```
sidebar view (client) --- agents, status, questions, labels ------ Paseo
        |
        +--- plugin server half --- atelier CLI --- studio files
                  |
                  +--- on turns, requests and reports: note them on the agent
                  +--- on turn end: clear unread
                  +--- on archive of a thread: atelier reconcile
                  +--- before archive of a workspace: warn
```

- **The CLI** owns all studio data and rules. Handing over, stopping and reconciling are CLI commands. Only the
  plain archiving of a thread is a call from the app to Paseo.
- **One query**, `atelier overview --json`, returns what the sidebar needs from one studio, and the backlog in part:
  all workstreams, closed ones included; the current leases; the active runs with their ticket, thread,
  worker, repository, host and stage; the number of inbox drafts; and the files that couldn't be read. A run is
  active until it has ended or another one continues it. `null` says that a ticket is in the inbox, that
  nobody holds it, or that a run has no worker yet. A run's `stage` is `accepted` once its ticket is, else
  `reported` once its report is saved, else `working`. Other fields are added when something needs them.
- **The query reads the studio's files only.** It asks neither Paseo nor GitHub, so neither can slow it
  down or break it. Whether an agent is alive, running or failed comes from Paseo's live data, and what it
  asks from there and from the plugin's notes. `atelier run requests` is for threads. The plugin asks
  each studio every 3 seconds, and there is no daemon or cache.
- **The plugin's server half** runs the CLI, and notes turns, requests and reports in the agents' Paseo
  metadata. It clears unread state. Apart from the commands that it is running, it holds no state.
- **The client half** draws the sidebar from Paseo's live agent data, the metadata, and the query. On each
  device it remembers which rows are expanded, and the last titles of workstreams and of the 500 newest
  tickets. It writes titles only when one is new or has changed.
- **Studios** are found by looking for `atelier.toml` in the directories of Paseo's projects, without
  the CLI, so that a missing CLI shows its error instead of hiding the view.
- **The view is offered by the plugin of the host that has a studio.** Paseo draws the view of the
  first host, sorted by server id, whose plugin has registered it, and the view's server calls always
  go to that host. So the client half registers the view only once its own server half has found a
  studio, and a host that only runs workers never offers it. Studios on several hosts at once are not
  supported, and moving the only studio to another host takes a reload of the plugin on the old one.

### Labels

The CLI labels agents in Paseo, so they can be grouped without it:

| Label | On | Set |
|---|---|---|
| `atelier.studio` | Threads, workers | At each lease, or at dispatch; on a replacement, when it starts |
| `atelier.workstream` | Threads, workers | At each lease, if the thread has a workstream; at dispatch, if the ticket has one; on a replacement, when it starts |
| `atelier.thread` | Workers | At dispatch, and again when a replacement takes over |
| `atelier.ticket`, `atelier.run`, `atelier.repository` | Workers | At dispatch |

Labels hold ids, never titles, apart from the repository's name and the studio, which is its absolute
directory with symlinks resolved. `atelier.thread` is the thread that dispatched the worker, or
the one that replaced it. "At dispatch" covers `run start` and `run continue`: the labels are part of the call that starts the worker,
so it never runs without them.

They are a copy: where they disagree with the CLI, the CLI wins. A thread keeps its workstream while it
works on an inbox ticket and after its leases end, with the exception that the main design gives under
"One workstream per thread". It also gets that label when a ticket it holds is moved out of the inbox. A
thread that has never leased a ticket appears under "Other agents". Agents from before the labels are
not converted.

## Error handling

- **The CLI is missing or fails.** One line at the top gives its error. Agents stay grouped by their
  labels, using the last known titles, or ids if there are none. A worker is under the thread that its
  label names, or under its workstream if that thread is gone. Labels don't say that a run has ended, so
  a worker whose run ended or was replaced still counts as one. The inbox count, the hosts of runs, runs
  without a listed worker, and accepted state are missing until it works again. Leases are unknown, so a
  thread that said it is finished counts as finished.
- **One studio fails or hangs.** Only that studio is affected: each is asked in its own call.
- **A file or folder can't be read.** The query names it and returns the rest. The sidebar doesn't say
  so. The lease and the runs of such a ticket are missing, so its worker is under "Other agents". A
  workstream whose file is damaged, or whose folder can't be read, keeps its last known title and the
  threads with its label.
- **A host is offline.** Its runs stay listed as the CLI last recorded them, marked as unreachable.
- **A thread can't be labelled.** The lease counts anyway, and the CLI warns with the reason. The next
  lease sets the labels again, and so does claiming the same ticket again. Paseo can't put a value with
  a comma, or with spaces around it, on a running agent. A studio in such a directory is never set as a
  thread's label, and its other labels are.
- **`set_status` input can't be read, or the call was refused.** It is treated as if the call wasn't made.
- **A turn can't be read when it ends.** It counts as one without a status, and the plugin's log says why.
  Its agent stays unread.
- **An unread mark can't be cleared.** It stays, and the plugin's log says why. Nothing else changes.
- **Handing over, stopping or starting a thread fails.** A notice, or the dialog, gives the CLI's error. If the app
  loses the plugin before it has heard the outcome, or the command was killed or printed something unreadable, it says
  that the outcome isn't known.
- **The reconcile after an archive fails.** The plugin's log says why, and the row "<ticket> has no thread" appears.
- **The view throws.** Paseo offers to switch back to its default view.

## Testing seams

- **CLI, existing seam:** the binary against a temporary studio with fake `paseo` and `gh`. Covers
  the query, labels at lease and dispatch, the replacement: name, leases, handover, two
  reconciles at once, and a failed start; and stopping: reports, kept workspaces, and a second try.
- **Plugin, pure functions:** from agents, metadata and the query to the rows of the sidebar, and
  from a turn's tool calls to a status. Every table in this spec is a set of cases here.
- **By hand, once:** the plugin in Paseo on desktop and on a phone, in a dark and a light theme.

## Verified facts (Paseo 0.23.0)

- `paseo logs --filter tools --json` shows `set_status` calls with their full input, and
  `AskUserQuestion` calls with their text, in a Claude agent's chat.
- `paseo run --label` and `paseo agent update --label` set labels. The second splits its value at commas
  and trims it (0.23.0), and no command removes a label.
- A sidebar view, which is drawn once for all hosts, can call the server half of the plugin that
  registered it, and a view that is registered late is still drawn.
- The agents that `useAgents` and `useAgent` return have their metadata, background work and pending
  permissions, on every host that the app is connected to. While a question or permission of the agent's own
  turn is open, its `status` is `running` and its `attentionReason` is `null`. A background subagent can ask
  for a permission after that turn ended, and then the `status` is `idle`. `AskUserQuestion` is one of kind
  `question`, with its text as the title, and a permission has the tool's name and a `detail`, such as the
  command.
- The app keeps its agents in the browser between loads, but saves each with an empty `pendingPermissions`.
  After a reload it asks the host only for agents that changed since, so a question or permission that was open
  before is missing from `useAgents` until the agent changes or its chat is opened. The saved status, unread
  mark, background work, labels and metadata are complete.
- `paseo.agents.ref(ref).refresh()` returns the agent as its host has it, and leaves what `useAgents` gives as
  it was. So the plugin asks once for each agent that isn't closed and hasn't changed since the app loaded.
  That is enough, because a prompt that opens or closes changes the agent's `updatedAt`, and the app hears of it.
- Background work doesn't include an agent's own subagents. `providerSubagents.list()` does, with a status,
  and Paseo starts a new turn of the agent when a subagent ends.
- `agent.turn.before` and `agent.turn.after` also run for the turns that background work or a subagent
  starts. A restart of the daemon in the middle of a turn runs no `agent.turn.after`.
- A refused tool call has the status `failed` in the timeline.
- `clearAttention()` in `agent.turn.after` clears an agent's unread mark at once, and Paseo doesn't set it again
  until the agent ends another turn. While a question or permission of the agent's own turn is open, the agent
  isn't marked unread.

- `workspace.archive.before` can warn, and the archive waits until the user confirms. For agents there is only
  `agent.archive.after`, which also runs for each agent of an archived workspace, and not for a deleted agent.
- A right-click and a long press both reach a plugin's rows, and a menu can be drawn over the whole app.
- A call from the app to the plugin is given up after 30 seconds, whatever the plugin still does.

From Paseo's documentation, not tested:

- `addSidebarView` replaces the sidebar list. The user selects it once in Settings.
- Child agents raise no attention. Detached ones do.

## Delivery

Part of the first version, with the backlog. It depends on leases, dispatch, reports and reconcile, and
on `needs_user` in the `agent-status` plugin in the user's dotfiles. On
one host, the host in a run's subtitle is always the same; it is shown from the start.
