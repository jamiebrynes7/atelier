# Atelier sidebar: design

Date: 2026-12-28
Supersedes: docs/specs/2026-12-27-atelier-design.md, "The board" (where it opens) and "Leases and
reconcile" (the row for a dropped lease with an active worker or open PR)

A Paseo sidebar view that shows which agents need the user, and which workstream each agent belongs
to. It is part of the Atelier Paseo plugin, together with the board.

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
  o CSV export                 1 >
-----------------------------------
Inbox                            4
Other agents                   2 >
```

| Part | Shows | Click |
|---|---|---|
| Needs you | One row per request: what is asked, with the workstream as a subtle subtitle. Errors first, then the longest waiting. Hidden when empty. | Opens the agent's chat |
| Workstream | A heading, for each workstream with a live thread or an active run | Nothing |
| Thread | Its Paseo title, and its number of active runs if it has any | Name: opens its chat. Count: expands its runs. |
| Run | The ticket's title, with the ticket's id, the repository and the host as a subtitle | Opens the worker's chat |
| Inbox | The number of drafts to triage, then the threads whose place is the inbox | Opens the board |
| Other agents | Collapsed. Every agent that has no other place. | Expands |

- A workstream can have several threads, and a thread serves one workstream. A thread names itself with
  `atelier thread name`, and is reminded of that at its first lease. The name is the Paseo title, so
  renaming it in Paseo is enough.
- Workstreams, and the threads in them, are listed oldest first, so rows don't move as states change.
- Threads start collapsed. Which ones are expanded is remembered on each device.
- A workstream without live threads or active runs appears only on the board. A closed one stays until
  its last thread is archived.
- An agent is live if Paseo lists it and it isn't archived. Workstreams go by when they were created,
  and threads by when Paseo created the agent.
- What is nested has a faint vertical line down from its parent, as in Paseo's file tree: the runs of a
  thread, the threads under "Inbox", and the agents under "Other agents".
- A run's subtitle looks like the second line of a workspace in Paseo's sidebar: the ticket's id, a small
  folder icon (`{}` above) with the repository, and a small laptop icon (`[]`) with the host's name. Its
  dot is level with the title.
- Finished threads are hidden. The menu can show them.
- Actions are in a menu, opened by right-click or long press. On a thread: archive. On a workstream:
  show finished threads, and archive them all.
- With more than one studio, each gets a heading above its workstreams. With one, there is none.
- A sidebar row opens the board, which is a full-page screen instead of a workspace tab.
- "Needs you" lists only what an agent is blocked on, or work that has stopped. Drafts to triage and
  workstreams to confirm stay on the board.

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

### Dots

| Dot | Thread | Run |
|---|---|---|
| Red | Its agent failed | Its worker failed |
| Yellow | It needs the user | Its worker needs the user |
| Blue | Running | Running |
| Green | | Its ticket is accepted and waiting to merge |
| Hollow | Waiting for something in flight | Handed over, and waiting for the thread, CI or a merge |

So far there are red, blue, and yellow for a pending permission. A thread or run with none of these has a
grey dot, also when its turn has finished. The agents under "Other agents" have the dots of Paseo's own
sidebar instead: green for a finished turn, and none when idle. An agent has failed until it runs again,
also after the user has opened its chat.

A thread's dot is about the thread alone. Its count turns yellow when one of its runs needs the
user, and red when one failed, so a collapsed thread still shows it. So far it only turns red.

## Who needs the user

An agent needs the user when one of these holds. The first match gives the row its text.

| Signal | Applies to | Text | Clears when |
|---|---|---|---|
| The agent failed | Both | "<name> failed" | It runs again |
| A pending permission or question in Paseo, which should include `AskUserQuestion` | Both | The question, or what is to be allowed | It is answered |
| An open request block in the worker's chat, as listed by the CLI | Workers | What the request asks | As `atelier-1r9z` defines: closed, replaced or reported |
| The last turn's final `set_status` call has `needs_user` | Threads | The value of `needs_user` | The thread's next turn starts |
| It is idle, with none of the above, nothing in flight, and not finished | Both | "Stopped without a request" | It runs again |

- **`needs_user` is a new optional field of `set_status`**, saying what the user has to do or decide,
  in at most 60 characters. `waiting_on` is then only for other things, such as CI. A call can set
  one of `needs_user`, `waiting_on` and `archivable`. Atelier reads fields only and never interprets
  their text, so a `waiting_on` that mentions the user doesn't count.
- **In flight** means, for a thread: an active run it holds, or background work such as
  `atelier wait`. For a worker: it has handed over its PR or report.
- **Finished** means that a thread's last `set_status` call said `archivable` and it holds no lease.
  A thread that says so while holding a ticket has stopped without a request.
- The tools recognised in a thread's chat are a list in the plugin, so another one can be added
  without changing the rest. Nothing requires `set_status`: without it, an idle thread shows as
  stopped, and the user archives it by hand.

## Unread agents

When an Atelier thread or worker finishes a turn and doesn't need the user, the plugin clears its
unread state in Paseo. Anything in the table above stays unread. Other agents are never touched.

Paseo may already have sent a notification by then. This fixes the badge, not the notification.

## Threads that go away

Every active run should have a thread. Workers outlive their thread by design, so archiving a thread
never kills work.

- **Archiving from the sidebar.** If the thread has active runs or unaccepted PRs, the plugin asks:
  hand over to a new thread, stop the runs, or cancel. Stopping ends each run as `abandoned` and
  archives its worker, unless that would lose uncommitted or unpushed work. PRs stay open. "Archive
  all" covers only finished threads.
- **Archiving a workspace.** The plugin warns if it holds a thread with active runs or a worker that
  has not handed over. Paseo blocks the archive until the user confirms.
- **Archiving any other way.** Paseo has no way to stop an agent from being archived, only to hear
  of it afterwards. The CLI then starts a replacement thread.

A replacement is started by `atelier reconcile`. The plugin runs it when a thread is archived, so
the replacement comes at once. Without the plugin, it comes with the next reconcile. This replaces
"Ask the user: hand over, or stop" for a dropped lease with an active worker or an open PR on a
ticket that is not accepted. The other rows of that table are unchanged.

The replacement:

- has the same name, and takes over all the old thread's leases in one step, under the same lock as
  other writes. Two reconciles at once start one replacement.
- starts with a handover: the workstream, the tickets with their decisions, each active run with its
  brief, worker and PR, open requests, and the old thread's id with its last messages. The ticket
  files are authoritative; the messages are context.
- runs in the old thread's workspace, or in a new one on the studio if that was archived too.
- is told that the previous thread was archived, and to check the state of each run before acting.

"Hand over" in the sidebar uses the same command. If a replacement can't be started, the run is
listed directly under its workstream, and "Needs you" says "<ticket> has no thread".

## Architecture

```
sidebar view (client) --- agents, status, questions, labels ------ Paseo
        |
        +--- plugin server half --- atelier CLI --- studio files
                  |
                  +--- on turn end: read the thread's request, clear unread
                  +--- on archive: atelier reconcile
```

- **The CLI** owns all studio data and rules. Archiving, handing over and stopping runs are CLI commands.
- **One query**, `atelier overview --json`, returns what the sidebar and the board need from one studio:
  all workstreams, closed ones included; the current leases; the active runs with their ticket, thread,
  worker, repository and host; the number of inbox drafts; and the files that couldn't be read. A run is
  active until it has ended or another one continues it. `null` says that a ticket is in the inbox, that
  nobody holds it, or that a run has no worker yet. Other fields are added when something needs them.
- **The query reads the studio's files only.** It asks neither Paseo nor GitHub, so neither can slow it
  down or break it. Whether an agent is alive, running or failed comes from Paseo's live data. Workers'
  open requests stay in `atelier run requests`. The plugin asks each studio every 3 seconds, and there is no
  daemon or cache.
- **The plugin's server half** runs the CLI, reads the last turn of a thread when it ends, and
  stores the request it found in the agent's Paseo metadata. It clears unread state. It holds no
  other state.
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
| `atelier.studio` | Threads, workers | At each lease, or at dispatch |
| `atelier.workstream` | Threads, workers | At each lease, if the thread has a workstream; at dispatch, if the ticket has one |
| `atelier.thread` | Workers | At dispatch, and again when a replacement takes over |
| `atelier.ticket`, `atelier.run`, `atelier.repository` | Workers | At dispatch |

Labels hold ids, never titles, apart from the repository's name and the studio, which is its absolute
directory with symlinks resolved. `atelier.thread` is the thread that dispatched the worker. "At
dispatch" covers `run start` and `run continue`: the labels are part of the call that starts the worker,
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
  without a listed worker, accepted state and workers' requests are missing until it works again.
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
- **`set_status` input can't be read.** It is treated as if the call wasn't made.
- **The view throws.** Paseo offers to switch back to its default view.

## Testing seams

- **CLI, existing seam:** the binary against a temporary studio with fake `paseo` and `gh`. Covers
  the query, labels at lease and dispatch, and the replacement: name, leases, handover, two
  reconciles at once, and a failed start.
- **Plugin, pure functions:** from agents, metadata and the query to the rows of the sidebar, and
  from a turn's tool calls to a request. Every table in this spec is a set of cases here.
- **By hand, once:** the plugin in Paseo on desktop and on a phone, in a dark and a light theme.

## Verified facts (Paseo 0.22.4)

- `paseo logs --filter tools --json` shows `set_status` calls with their full input, and
  `AskUserQuestion` calls with their text, in a Claude agent's chat.
- `paseo run --label` and `paseo agent update --label` set labels. The second splits its value at commas
  and trims it (0.23.0), and no command removes a label.
- A sidebar view, which is drawn once for all hosts, can call the server half of the plugin that
  registered it, and a view that is registered late is still drawn.
- The agents that `useAgents` and `useAgent` return don't have their pending permissions, and an agent
  with an open question looks like a running one. "Needs you" has to read them from the SDK's agent
  list, for each host.

From Paseo's documentation, not tested:

- `addSidebarView` replaces the sidebar list. The user selects it once in Settings.
- A plugin can read agent labels, metadata, pending permissions and background work, and can clear
  an agent's unread state.
- `workspace.archive.before` can warn and block. For agents there is only `agent.archive.after`.
- Child agents raise no attention. Detached ones do.

## To verify before relying on them

- That `AskUserQuestion` arrives as a pending question with its text.
- That clearing unread state right after a turn ends isn't overwritten by Paseo setting it.
- That a long press or right-click menu can be built with what plugins may import.

## Delivery

Part of the first version, with the board. It depends on leases, dispatch, reports and reconcile, and
on `needs_user` in the `agent-status` plugin in the user's dotfiles. That change comes first and covers
the tool's schema and description, the status card, and the Stop hook's reminder. Statuses saved
before it stay valid. On
one host, the host in a run's subtitle is always the same; it is shown from the start.
