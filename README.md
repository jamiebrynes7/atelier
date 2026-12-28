# Atelier

Orchestrates coding agents across many repositories, on top of [Paseo](https://paseo.sh).

Tickets, specs and run history live in one private git repository. Threads there design and
direct the work, and workers carry it out in each project's own worktrees.

The CLI can create a studio, the repository that holds all this, register the projects it works on,
capture tickets in its inbox and triage them into workstreams:

```bash
atelier studio init ~/studio
export ATELIER_STUDIO=~/studio
atelier repository add ~/code/atelier
atelier ticket add "Show stale PRs on the board" --repo atelier --label board
atelier ticket list
atelier workstream add "Board"
atelier ticket move <ticket> <workstream>
atelier ticket ready <ticket>
```

Edit the text of tickets, workstreams and specs as files, then run `atelier commit <files>`. The
same goes for settings: `.atelier/config.toml` holds the studio's, and each repository has a
`config.toml` and a `brief.md` in `.atelier/repositories/<name>/`.

`atelier repository refresh` fast-forwards the local checkouts to their base branches. It leaves a
checkout alone, and says why, if it has uncommitted or untracked files, is on another branch, or has
commits that origin lacks.

`atelier repository import <name>` turns a registered project's beans into workstreams and tickets
that keep their ids; add `--preview` to see the summary first. The project itself is only read. Once
the import worked, delete its `.beans/`, so that it has one tracker.

It commits every change but never pushes. The design is in
[docs/specs/2026-12-27-atelier-design.md](docs/specs/2026-12-27-atelier-design.md).
