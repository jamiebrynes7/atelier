# Atelier

Orchestrates coding agents across many repositories, on top of [Paseo](https://paseo.sh).

Tickets, specs and run history live in one private git repository. Threads there design and
direct the work, and workers carry it out in each project's own worktrees.

The CLI can create a studio, the repository that holds all this, and capture tickets in its inbox:

```bash
atelier studio init ~/studio
export ATELIER_STUDIO=~/studio
atelier ticket add "Show stale PRs on the board" --repo atelier --label board
atelier ticket list
atelier ticket history <id>
```

It commits every change but never pushes. The design is in
[docs/specs/2026-12-27-atelier-design.md](docs/specs/2026-12-27-atelier-design.md).
