# Using Atelier

How to set up and look after a studio. `atelier <command> --help` describes each command, and the
[design spec](specs/2026-12-27-atelier-design.md) the ideas and terms. The spec is a record of the plan, so
parts of it aren't built, and the layout of a studio is the one below.

## Find your way around a studio

```
atelier.toml              # which agents work for you, and write up your ideas
hosts/local/config.toml   # this computer: where checkouts are, how many workers may run
repositories/<name>/
  config.toml             # one repository's settings
  brief.md                # added to the brief of every worker in that repository
instructions/             # your own instructions for workers, if you write any
kinds/<name>/             # a kind of ticket that you define or change
  config.toml             # what it is for, and what it delivers
  ready.md                # what a ticket needs before it is ready
  work.md                 # how a worker goes about it, and proves the result
inbox/<ticket>/           # tickets without a workstream
workstreams/<workstream>/
  workstream.md
  specs/
  tickets/<ticket>/
archive/                  # closed tickets and workstreams, in the same layout
```

A ticket's folder holds `ticket.md`, its history, its runs and, for a finished probe, `outcome.md`.

You can edit settings, briefs, instructions, kinds, specs and the text of tickets, workstreams and outcomes by
hand. Run `atelier commit <files>` afterwards, which checks them first. The fields at the top of a ticket
or workstream change only through commands. Atelier commits to the studio but never pushes it.

## Change the settings

`hosts/local/config.toml`, which you create yourself:

```toml
checkout_root = "~/code"
worker_cap = 3
```

`checkout_root` is an absolute path or starts with `~/`. Checkouts are laid out below it as
[ghq](https://github.com/x-motemen/ghq) does it. `worker_cap` is how many workers may run at a time, 3 if
you leave it out.

`atelier.toml` says which agent the workers use:

```toml
[worker]
provider = "claude"
model = "<model>"
permission_mode = "auto"
```

`provider` is required before a worker can start. The other two are optional. All three take the names that
Paseo uses. A `[worker]` table in a repository's `config.toml` overrides them there, and
`atelier repository show <name>` prints the result.

A `[capture]` table with a `provider` and a `model`, both optional, sets the agent that
[writes up an idea](#capture-an-idea). A small model is enough. What you leave out comes from `[worker]`, and
`atelier studio show` prints the result.

## Use the sidebar

The plugin has a sidebar that lists your threads by workstream, each with its active runs, and counts the
drafts in the inbox. "Needs you" at its top lists what your agents are blocked on: click a row to open the
chat. A thread from before Atelier labelled threads is under "Other agents" until it holds a
ticket. Select it in Paseo
under Settings → Sidebar → Sidebar view. It is offered once a studio's folder is a project in Paseo.
Paseo's daemon needs `atelier` on its `PATH`, in the version that the plugin comes from.

Right-click a thread, or press and hold it, to archive it. If it still has unfinished runs, you can hand them over to
a new thread or stop the work instead. The menu of a workstream's heading, and of "Inbox", archives all threads that
are finished there.

## See the whole backlog

"Backlog", at the top of Paseo's sidebar, opens a screen with every open ticket, by workstream and with the inbox last.
"Inbox" in Atelier's sidebar view opens it at the inbox. Click a ticket to read it beside the list, and "About"
for the text of its workstream. The icon before a title shows whether the ticket is running, held by a thread, ready,
blocked or a draft: point at the row for the word.

Search by title or id, or choose one repository. The device remembers that choice and the groups that you
unfolded. Nothing can be changed here: ask a thread, or use the CLI. Changes show within about 10 seconds.

## Use the ticket panel

Beside a thread's chat, the plugin's panel "Tickets" lists the tickets that the thread holds. Beside a
worker's chat it shows what happened to that worker's ticket. It is a tab of Paseo's Explorer, added the first
time you open such a chat in a workspace. If you closed it, the "+" beside the Explorer's tabs opens it again.

Click a ticket for its history, and an event for what it is about. Right-click a ticket, or press and hold it,
to open its file.

At the panel's lower edge, "Finished" unfolds the tickets that the thread held when they were closed. After a
handover they stay beside the old thread's chat. `atelier thread finished` lists the same.

## Read a worker's chat

The plugin folds the brief at the start of a worker's chat to one row, "Worker brief". Click it for the full text.

An accepted report is a card in the place of its tool call: the outcome, the pull request, the summary, and the
criteria, unmet ones first with the reason. Click a met criterion for its evidence, a follow-up for why it isn't done
now, and "Decisions" for the choices that the brief left to the worker. A probe's card has its answer, recommendation
and evidence. A criterion shows only its id, such as `c1`, while `atelier run show` can't be read.

With Paseo's chat display "Collapse turns", unfold the turn to see the card. If another plugin also redraws tool calls,
the one that comes first in Paseo's config draws the report.

## Capture an idea

Type `/capture <idea>` in any chat in Paseo. An agent in the background turns it into a draft in the inbox, with
a title, a description, a kind and the repositories that the text names, and your own words at the end. The
chat's agent sees nothing of it. A pill above the composer shows how it goes: click it for the draft, or for the
reason if nothing was filed. Type the command without attachments: Paseo offers no such commands while the
composer has one.

It needs exactly one studio among Paseo's projects. An idea is filed as you typed it if the agent fails or takes
longer than a minute. One that is still being written up can be lost when Paseo's daemon stops or the plugin
reloads.

The agent isn't meant to do anything but file the idea. With Claude and OpenCode its other tools are off. With
Codex it can still read files and run commands, in a sandbox where it can't change files, and may use the MCP
servers in your own Codex settings. Any other provider decides by itself which tools run without asking, and only
what it asks for is refused.

## Set up merging on GitHub

`merge_policy` and `merge_method` in a repository's `config.toml` say how its pull requests are merged.
They take the values that `atelier repository add --help` lists for `--merge` and `--merge-method`. The
repository on GitHub has to allow the method.

GitHub decides whether a pull request is ready to merge. Add a ruleset there that names your CI checks as
required. Without one, a pull request can be merged before a check that starts late has appeared.

## Say what kind of work a ticket is

Each ticket has a kind, such as `bug` or `chore`, that says what it delivers, what it needs before it is ready
and how its worker proves the result. `atelier kind list` names the kinds, and `atelier kind show bug` prints
the texts of one. A new ticket is an `idea`, which can't become ready until you give it another kind:

```bash
atelier ticket edit <ticket> --kind bug
```

A ticket from before there were kinds has none. Give it one in the same way before a run can start.

## Work that takes several steps

Merging a ticket's pull requests doesn't close it. The thread keeps the ticket, and either closes it with
`atelier ticket close` or starts another run. So a feature flag that is added, raised over some days and then
removed is one ticket with two pull requests. You approve the ticket once, and what it blocks waits until it
is closed.

Such a ticket has criteria for each step. The thread names those that a run is about, and the worker sees and
reports on only these:

```bash
atelier run start <ticket> --repo <name> --context <file> --criterion c1 --criterion c3
```

`atelier ticket show` and `atelier ticket close` name the criteria that aren't covered. One is covered if the latest
report of a merged run on its current wording says that it is met. The ticket can be closed anyway: no run can prove
a criterion such as "at 100% for a week", so the thread writes in the ticket what proves it.

If the thread goes away in between, `atelier ticket list` marks the ticket with `(merged, not closed)`, and
[`atelier reconcile`](#pick-up-work-that-was-left-behind) lists it. Close it, or have a new thread claim it.

## Define a kind of your own

If some of your work needs rules that the built-in kinds don't have, give it a kind. For feature flags that
go out in steps, `kinds/rollout/config.toml` is:

```toml
description = "A feature flag goes out in steps"
delivers = "pull-request"
```

`delivers` is `pull-request` or `answer`, and decides how a ticket is worked on and accepted. Two more files
are optional. `ready.md` tells the thread what a ticket needs before it is ready, such as who owns the flag.
`work.md` tells the worker how to go about it and prove the result. It is a template with the variables
[listed below](#change-how-workers-work), but `review_level` only if the kind delivers a pull request.

```bash
atelier commit kinds/rollout/config.toml kinds/rollout/work.md
atelier ticket add "Roll out the new search" --kind rollout
```

Two optional keys in `config.toml` say how the backlog in Paseo shows the kind. `icon` is a name as written on
[lucide.dev](https://lucide.dev/icons), and `color` one of those that `atelier kind list --help` names:

```toml
icon = "flask-conical"
color = "green"
```

Without them, a kind of your own gets a gray tag, and a built-in kind keeps its look. `atelier commit` refuses a color
that it doesn't know and an icon that isn't written like a name. Neither ever stops a ticket: the kind is shown with
the default, and `atelier kind list` says why. An icon that your version of Paseo doesn't have isn't noticed: the
kind then shows without one.

Update Atelier everywhere you use the studio before you add these keys. A version from before them
takes the kind for broken, and starts no runs for its tickets.

To change a built-in kind, use its name for the folder and add only the files that you want to replace. Start
from the texts that `atelier kind show <name>` prints. What a built-in kind delivers can't change, and `idea`
can't be replaced.

A kind with any other mistake can't be used until you correct it, also if it replaces a built-in one. `atelier kind list`
names the file and the problem. If you change what your kind `delivers`, tickets that already had runs can
finish the open ones, but not start others. A run that is continued then has no section for the kind in its brief.

## Change how workers work

Workers follow built-in instructions, and you can replace each of these texts with a file in the studio:

| File in `instructions/` | Tells a worker |
|---|---|
| `change.md` | how to deliver a change |
| `continue.md` | how to go on with an earlier run's work |
| `probe.md` | how to answer a question |
| `asking-the-user.md` | how to reach you |

Start from the text in use:

```bash
mkdir -p instructions
atelier studio instructions change > instructions/change.md
atelier commit instructions/change.md
```

To return to the built-in text, `git rm` the file and commit that with git.

If the ticket's kind has a text for workers, the brief has it in the section "This kind of work", before these
instructions. Let your `change.md` refer to it for what proves the result, and say what to do without it, as the
built-in text does.

The files are [Jinja templates](https://docs.rs/minijinja/latest/minijinja/syntax/). They can use `run`,
`ticket`, `title`, `repository`, `branch`, `base_branch` and `base_commit`. `change.md` and `continue.md`
also have `review_level`, which is `full` or `light`:

```
{% if review_level == "full" %}
Ask the user to review the change.
{% endif %}
```

Filters, tests such as `is defined`, and including other files are not available.

## Update Atelier and its plugin

```bash
nix profile upgrade atelier --refresh
nix build github:jamiebrynes7/atelier#plugin --refresh --out-link ~/.local/state/atelier/plugin
paseo plugin reload atelier
```

## Find out why the plugin doesn't work

`atelier run start` is refused while the plugin isn't running. Then `paseo plugin ls` shows its state and
`paseo plugin logs atelier` its output.

## Pick up work that was left behind

If you archive or delete a thread in Paseo itself, its tickets have nobody to look after them. `atelier reconcile`
finds them and corrects what is safe. If a run was still going, it starts a new thread that takes over all the
tickets, with the same title and settings. The plugin runs it when you archive a thread, but Paseo doesn't tell it
of a deleted one. After a minute, "Needs you" then says that the ticket has no thread. Right-click that row to start
one. What is left is listed with what you can do about it. With
`--json`, each entry has its next steps in `options`, and one of these as its `finding`:

| `finding` | Meaning |
|---|---|
| `thread_gone` | A run or pull request is open without a thread |
| `not_merged` | The ticket is accepted, but its pull request isn't merged |
| `merged_not_closed` | The ticket's work was merged, no run is open, and no thread holds it to go on or close it |
| `merged_unaccepted` | Something was merged that wasn't accepted |
| `closed_unmerged` | The pull request was closed without a merge |
| `worker_gone` | The worker is gone and never reported |

Apart from `not_merged`, these are mostly runs whose ticket no thread holds.

A thread whose chat has become long can hand over by itself. Tell it to, and it runs
`atelier thread replace --note <file>`. The new thread reads the tickets, the note and the last messages, so
decisions belong in the tickets before that. The old thread is archived at the end.
