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
atelier run start <ticket> --kind change --repo atelier --context task.md
```

The worker gets its own worktree, on a new branch from the latest commit of the base branch, and a
brief that needs no access to the studio. `--context` is what the thread writes for it; atelier adds
the ticket's title and criteria, the repository's `brief.md` and how to report. A `change` delivers a
`ready` ticket as a PR. A `probe` answers a question, also for a draft in a workstream, and is never
merged. The provider, model and permission mode come from `[worker]` in the settings. Each run is
recorded in the ticket's folder, under `runs/`.

Before the worker of a `change` asks for your review or opens the PR, it has the change reviewed by
subagents and applies what they find. Each review is a skill on the worker's machine, named in the
settings:

```toml
[[reviews]]
skill = "<name of the skill>"
```

The reviews in a repository's settings replace the studio's. `reviews = []` there, above any
`[table]`, means none.

A worker asks and reports through three tools: `atelier_request`, `atelier_request_done` and
`atelier_report`. They come from Atelier's Paseo plugin, which gives them only to the workers that
`run start` created and refuses a report that is incomplete. Each call stays in the worker's chat.
`run start` needs the plugin to be running in Paseo; every other command works without it. To install
it, with plugins turned on in Paseo:

```bash
nix build .#plugin --out-link ~/.local/state/atelier/plugin
paseo plugin install ~/.local/state/atelier/plugin
```

After an update of Atelier, build it again and run `paseo plugin reload atelier`.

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
run with its report and open request. `requests` lists what the workers of all active runs are waiting
for, with the link to answer it.

At most three workers run at a time. To change that, set `worker_cap` in `hosts/local/config.toml`.
A run holds its slot until its report is saved, it ends, or Paseo says that its worker is archived
or deleted. If atelier is killed during a dispatch, the run stays without a worker and keeps its
slot.

Edit the text of tickets, workstreams and specs as files, then run `atelier commit <files>`. The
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
