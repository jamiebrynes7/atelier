---
# atelier-u9ou
title: Capture ideas in an orchestrator repository
status: in-progress
type: task
priority: high
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-28T09:52:36Z
parent: atelier-s98w
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — Data: Layout, Tickets, Writes; Error handling; Testing seams

## What to build

The first usable `atelier` command. It sets up an orchestrator repository, takes a new ticket into the inbox, and lists and shows tickets as text or JSON. This ticket also brings the Rust project, its Nix flake, its tests and CI, and the write path that every later command uses.

## Acceptance criteria

- [ ] `atelier init` in an empty directory creates a git repository with Atelier's layout and an initial commit.
- [ ] `atelier init` in an existing git repository adds the layout in a commit of its own, and leaves existing files, history and uncommitted changes untouched. Running it again changes nothing and says so.
- [ ] Adding a ticket creates a `draft` in the inbox with a neutral id, priority `normal` unless given, and any labels and repositories given.
- [ ] Listing sorts by priority, and both list and show have JSON output.
- [ ] Each write makes one commit containing only the files it changed, even when other files are modified or staged.
- [ ] Ten processes adding tickets at once all succeed, with ten distinct ids and ten commits.
- [ ] With an unreachable remote, a write succeeds promptly and the failed push is reported. With a working remote, the commit arrives there without a separate command. With no remote, writes work without an error.
- [ ] With one malformed ticket file present, commands that touch it name the file and refuse to write to it, while other tickets still list and update.
- [ ] The flake builds the CLI and exposes it as an installable package, and CI runs the build and tests on every PR.

## Notes

- The user confirmed Nix, with a flake in this repository that their dotfiles consume, and that `init` must work on an existing repository.
- The layout has no place for a project's configuration until a project is registered, which is a separate ticket.

## Decisions

- The first PR is only the skeleton: workspace, flake, CI, lint rules, CLAUDE.md, and an `atelier` binary with `--version`.
- Two crates, so that a daemon or an app can replace the CLI later: `atelier-core` holds the domain logic, `atelier-cli` is a thin front end.
- Ticket fields are YAML front matter, through `serde-saphyr`. Config files are TOML.
- Git is the `git` executable. The write lock is the standard library's `File::lock` on a file inside `.git/`. No async runtime.
- Platforms are `aarch64-darwin` and `x86_64-linux`. CI checks Linux on PRs, and macOS as well on master. It uses the nimbus cache.
