# Atelier

Orchestrates coding agents across many repositories, on top of [Paseo](https://paseo.sh).

Tickets, specs and run history live in one private git repository. Threads there design and
direct the work, and workers carry it out in each project's own worktrees.

The CLI can create a studio, the repository that holds all this, register the projects it works on,
capture tickets in its inbox and triage them into workstreams:

```bash
atelier studio init ~/studio
export ATELIER_STUDIO=~/studio
mkdir -p ~/studio/hosts/local
echo 'checkout_root = "~/workspace"' > ~/studio/hosts/local/config.toml
atelier commit ~/studio/hosts/local/config.toml
atelier repository add ~/workspace/github.com/jamiebrynes7/atelier
atelier ticket add "Show stale PRs on the board" --repo atelier --label board
atelier ticket list
atelier workstream add "Board"
atelier ticket move <ticket> <workstream>
atelier ticket ready <ticket>
```

Each host declares its `checkout_root`, an absolute path or one that starts with `~/`, in
`hosts/local/config.toml`. Every checkout is inside it, where [ghq](https://github.com/x-motemen/ghq)
would put it: `<root>/github.com/<owner>/<name>`. `repository add` refuses a checkout that is somewhere
else, and one without a remote on GitHub.

A thread, which is a Paseo agent, runs `atelier ticket claim <ticket>` before working on a ticket and
`atelier ticket release <ticket>` to give it back. The lease is recorded under the agent's id, and
other threads are refused while it stands. It lasts while the agent is idle or closed. Once the agent
is archived or deleted, another thread can take the ticket over. If Paseo can't be reached, atelier
says so and leaves the lease alone.

The thread that holds a ticket starts a worker for it:

```bash
atelier run start <ticket> --repo atelier --context task.md
```

The worker gets a worktree of the project, on a new branch from the latest commit of the base branch,
and a brief that needs no access to the studio. `--context` is what the thread writes for it; atelier adds
the ticket's title and criteria, the outcomes of the probes that blocked it, the repository's
`brief.md`, how to work and how to report. The ticket has to be `ready`, and its kind decides what the
run is: a change delivers a PR, and a probe answers a question and is never merged. The provider, model
and permission mode come from `[worker]` in the settings. Each run is recorded in the ticket's folder,
under `runs/`.

A ticket is a change unless you say that it is a probe:

```bash
atelier ticket add "Is SQLite fast enough?" --kind probe
atelier ticket block <change> --on <probe>
atelier ticket ready <probe>
atelier run start <probe> --repo atelier --context question.md
atelier run collect <run>
atelier ticket accept <probe> --outcome found.md
```

`ticket edit --kind` can change the kind while the ticket is a `draft` without runs. A probe is approved
without a review level. It ends with an outcome, in Markdown that the thread writes: the answer in
short, what you decided because of it, what is still uncertain, and the branch if one was pushed. It
becomes part of briefs, so it has no headings above `####`. It is written outside the ticket's folder:
`ticket accept --outcome`, with a file or `-` for stdin, saves it as `outcome.md` beside `ticket.md` and
closes the ticket as `done`. That needs a run that answered, and is refused while a run of the ticket is
open. A probe that failed leaves its ticket `ready` for another run.

`run start` and `run continue` put the outcome of each `done` probe that directly blocks the ticket in
the brief, and are refused if its `outcome.md` is missing or empty. `ticket show` prints it. Correct it
later in the file, and commit that with `atelier commit`. A reopened probe keeps its outcome, but it is
in no brief until the probe is accepted again, with a new one.

All runs of a ticket in one repository share one workspace in Paseo, with its worktree. The first run
creates it, and a later one switches it to a branch of its own; the earlier branches stay. `run start`
is refused while an earlier run of the ticket in that repository is open, which it is until it has
ended, also after its report. It is refused too while an earlier worker there is in the middle of a
turn, or if the worktree has uncommitted changes, which atelier never discards. The earlier workers are
archived once the new one has started.

When a PR needs more work, a new worker goes on in the same workspace, on the same branch and PR:

```bash
atelier run continue <run> --because ci --context failure.md
```

The reason is `ci` (CI failed), `conflict` (the PR conflicts with its base branch), `gap` (a criterion
isn't really met), `user` (you want something changed after approving) or `gone` (the worker stopped or
disappeared before it reported). The new run has a brief of its own, with the reason, `--context`, the
criteria, the outcomes of probes, the PR and the last report. If the earlier run has reported, it stays
open and both land with the PR. If not, it ends as `abandoned`, and the new run takes over its slot. An
`accepted` ticket is `ready` again. After three runs for a failed CI on the same PR, another one needs
`--approved`, with which the thread says that you agreed. Only a change can be continued, and only the
last run in a line.

A run that will never finish is ended by hand:

```bash
atelier run end <run> --as abandoned --reason "Not needed any more"
```

`abandoned` leaves the ticket as it is. `rejected` says that the design was wrong, so the ticket is a
`draft` again; a worker's report that says `rejected` does the same. Both also end the earlier runs that
this one continued. If the run never got a worker, because its dispatch was interrupted, `abandoned`
ends that run alone. An open PR is named and not closed.

Both commands are refused while the worker's turn has not ended, or if it made a report that is not
saved yet.

The studio decides how its workers work and how they reach you, in up to four files:

```
instructions/
  change.md            # how to work, for a change
  continue.md          # how to work, for a run that continues another
  probe.md             # how to work, for a probe
  asking-the-user.md   # how to ask you
```

Atelier has a built-in text for each file that is missing. The one for a change has two fresh
subagents review it, one for bugs and one for design, before the worker asks for your review or opens
the PR. To write your own, start from the text in use:

```bash
cd ~/studio
mkdir -p instructions
atelier studio instructions change > instructions/change.md
atelier commit instructions/change.md
```

To go back to the built-in text, `git rm` the file and commit that.

The files are [Jinja](https://docs.rs/minijinja/latest/minijinja/syntax/) templates with the variables
`run`, `ticket`, `title`, `repository`, `branch`, `base_branch` and `base_commit`. `change.md` and
`continue.md` also have `review_level`, which is `full` or `light`:

```
{% if review_level == "full" %}
Ask the user to review the change.
{% endif %}
```

A line that holds only tags or comments leaves no empty line behind. A variable that a file first
sets inside a condition or loop can't be used after it. Set it before instead: a condition can then
change it, a loop can't. There are no filters or tests, and a file can't include another.

`atelier commit`, `run start` and `run continue` refuse an empty file, wrong syntax and an unknown variable. The rest
of the brief, such as the task and how to report, is atelier's own.

A worker asks and reports through three tools: `atelier_request`, `atelier_request_done` and
`atelier_report`. They come from Atelier's Paseo plugin, which gives them only to the workers that
atelier started and refuses a report that is incomplete. Each call stays in the worker's chat.
`run start` and `run continue` need the plugin to be running in Paseo; every other command works without it. To install
it, with plugins turned on in Paseo:

```bash
nix build .#plugin --out-link ~/.local/state/atelier/plugin
paseo plugin install ~/.local/state/atelier/plugin
```

After an update of Atelier, build it again and run `paseo plugin reload atelier`.

The plugin also has a sidebar, which lists every agent and shows how many ideas wait in the inbox. Select
it in Paseo under Settings → Sidebar → Sidebar view. It is offered once a project in Paseo is a studio,
on one host only, and that host's daemon needs `atelier` on its `PATH`.

Three commands read what workers said through those tools:

```bash
atelier run collect <run>
atelier run show <run>
atelier run requests
```

`collect` saves the worker's latest report as `report.json` with the run and records it in the ticket's
history. It checks the report again and, if something is wrong, names every problem and saves nothing.
A probe ends with its report, and so does a change that reports `rejected` or `failed`. A `completed`
change stays open, and a newer report replaces the saved one until the run has ended. `show` prints a
run with the runs it continues and is continued by, its report, its open request and what GitHub says about its PR: the newest commit, the checks,
and whether it is ready to merge or why not. `requests` lists what the workers of all active runs are
waiting for, with the link to answer it.

A thread doesn't have to look for any of this itself. It runs this in the background and ends its turn:

```bash
atelier wait --timeout 115m
```

`wait` returns when something happens to a run that has not ended, on any ticket that the thread holds,
and prints the ticket, the run and the event, with `--json` as JSON:

- the worker reported. The report is collected as by `run collect`, once the worker's turn has ended, or
  returned with its problems.
- the worker asks the user for something, or waits for a permission in Paseo.
- CI passed or failed for the newest commit of the PR. Two checks in a row have to show it, because
  GitHub creates some checks late. If CI passed and the PR still can't be merged, it says why.
- the PR was merged or closed on GitHub, or has a conflict.
- the worker failed, is archived or deleted, or stopped: it was idle for 20 minutes without a report or
  an open request. The worker of a run that was continued no longer counts.

It checks every 30 seconds and covers runs that start later. Each event is returned once, also one that
happened while nothing was waiting, or that another command recorded first. After a wait that was
killed, an event can come twice. What was returned is noted for each thread in the studio's git
directory. A thread can have one wait at a time.

The wait ends without events when the thread has nothing in flight, or after `--timeout`, which counts
the time that the computer sleeps. A short outage of Paseo or GitHub doesn't end it. After 15 minutes of
failures in a row from the same source, not counting sleep, it fails and names the source. A wait that
ends while a source can't be asked says so on stderr.

What happens outside the studio is recorded in the ticket's history before it is returned.
`atelier ticket history <ticket>` also asks Paseo and GitHub, and marks what is not recorded yet.

When the thread has checked a report against the criteria, it accepts the ticket and merges it:

```bash
atelier ticket accept <ticket> --checked <commit>
atelier ticket merge <ticket>
```

`accept` needs a saved report from every run that wasn't rejected, failed or abandoned. `--checked` is
the full hash of the commit that was checked, once for each PR. It must be the PR's newest commit, and
GitHub must consider the PR ready to merge, into the repository's `base_branch`. A ticket without a PR
to merge is `done` with that. A probe is accepted with `--outcome` instead, as described above.

`merge` merges only the accepted commits, then marks the runs as `landed`, and closes and archives the
ticket once all its PRs have merged. After a new push, accept again. It can be run again at any time: a
PR that was merged on GitHub is only recorded, whichever branch it was merged into. Two settings in a
repository's `config.toml` say how it merges:

- `merge_policy`: `ask` needs `--approved`, with which the thread says that you agreed. `auto` doesn't.
- `merge_method`: `rebase` (the default), `squash` or `merge`. GitHub has to allow it for the repository.

GitHub decides whether a PR is ready, so name the checks that a merge needs as required in a ruleset
there. Without one, a check that GitHub creates late can be missed, and a repository without CI is
ready at once. Both commands need [`gh`](https://cli.github.com), logged in.

When a ticket closes, as `done` or `scrapped`, the workspaces of all its runs are archived in Paseo, with
their workers. A workspace is kept while the turn of a worker in it hasn't ended, or if the worktree has
uncommitted changes. That of a change is also kept if its commit is on no branch on GitHub. The ticket
closes anyway, and the command names what it kept and why. `atelier run clean` tries again for all closed
tickets.

When a thread is archived or deleted, nothing keeps the records of its tickets up to date any more. This
finds those tickets, and the ones without a lease that have an open run, and compares them with Paseo
and GitHub:

```bash
atelier reconcile
```

It leaves every other ticket alone, and corrects only what is safe:

- An `accepted` ticket whose PRs were all merged at the accepted commit is closed, with the same result
  as `ticket merge`. If one PR landed, that of a run which was ended doesn't have to be merged, but it
  must no longer be open.
- A run whose start was interrupted ends as `failed`. A new workspace and its branch are removed if no
  agent, commit or change is in it. Anything else that the start left is named, here and in the run's
  record, and kept. A start that is still going is left alone, however long it takes.
- The lease of a thread that is gone is removed if the ticket has no open run and no open PR. A PR that
  was closed or merged after its run had ended doesn't count, and isn't listed.

The rest it lists for you, with what can be done:

| `finding` in the JSON | What it means | What you can do |
|---|---|---|
| `thread_gone` | A run or PR is open, and no thread looks after it | Have a thread claim the ticket |
| `not_merged` | The ticket is `accepted`, but its PR isn't merged yet | Have a thread claim it and merge |
| `merged_unaccepted` | A PR was merged that wasn't accepted, or at another commit than the accepted one | Have a thread check what was merged |
| `closed_unmerged` | A PR was closed without being merged | End the run, or reopen the PR |
| `worker_gone` | The worker is archived or deleted and never reported | Continue the run because of `gone`, or end it |

A finding also says if the worker made a report that is not saved. The thread that claims the ticket gets
it from `atelier wait` or `run collect`. What happened outside the studio is recorded in the ticket's
history, as `wait` does.

`reconcile` never merges, closes a PR, or starts, stops or archives an agent that is at work. Anyone can
run it, also outside Paseo, and as often as they like: a second run lists the open points again and
changes nothing. If Paseo or GitHub can't be reached, or a ticket can't be read, it says so, leaves alone
what depends on that, does the rest and exits with an error. If the PR of an ended run can never be
looked up again, `ticket merge` still closes an accepted ticket, because it ignores ended runs. Findings
are no error. `--json` prints all of it, as `corrected`, `findings`, `unchecked` and `failed`.

Once all tickets of a workstream are closed, `atelier workstream list` says that it waits for you to
confirm it, which `atelier workstream done <workstream>` does.

At most three workers run at a time. To change that, set `worker_cap` in `hosts/local/config.toml`.
A run holds its slot until its report is saved, it ends, or Paseo says that its worker is archived
or deleted. If atelier is killed during a dispatch, the run stays without a worker and keeps its
slot until `atelier reconcile` or `run end` ends it.

Edit the text of tickets, outcomes, workstreams and specs as files, then run `atelier commit <files>`. The
same goes for settings: `atelier.toml` holds the studio's, and each repository has a
`config.toml` and a `brief.md` in `repositories/<name>/`.

`atelier repository refresh` fast-forwards the local checkouts to their base branches. It leaves a
checkout alone, and says why, if it has uncommitted or untracked files, is on another branch, or has
commits that origin lacks.

`atelier repository import <name>` turns a registered project's beans into workstreams and tickets
that keep their ids; add `--preview` to see the summary first. The project itself is only read. Once
the import worked, delete its `.beans/`, so that it has one tracker.

It commits every change but never pushes. The design is in
[docs/specs/2026-12-27-atelier-design.md](docs/specs/2026-12-27-atelier-design.md).
