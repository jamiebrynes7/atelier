---
# atelier-vwfn
title: Add project repositories and refresh their checkouts
status: completed
type: task
priority: high
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-28T14:58:43Z
parent: atelier-s98w
blocked_by:
    - atelier-u9ou
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — Data: Layout; Workflow: Design

## What to build

The user registers the projects an orchestrator repository works on, each with its own folder of settings. Before planning, one command brings the local checkouts up to date, or stops and says why it can't.

## Acceptance criteria

- [x] Registering a local checkout records its GitHub remote, path, base branch and merge policy in that repository's own folder, with a place for `brief.md`.
- [x] A checkout without a GitHub remote is refused with that reason.
- [x] Refreshing fast-forwards a clean checkout on its base branch to the fetched remote branch.
- [x] Refreshing a checkout that is dirty, on another branch or has diverged changes nothing in it, and names the repository and the reason.
- [x] Worker provider, model and permission mode are read from the main configuration and can be overridden per repository. The CLI shows the resulting values for a repository.
- [x] An unknown setting or an invalid value fails with the file and setting named.
- [x] Adding a ticket for a repository that isn't registered is refused.

## Notes

- Dirty checkouts stop planning for every repository, including system repositories edited in place. The user chose this over reading the fetched branch.

## Summary of Changes

- `atelier repository add`, `list`, `show` and `refresh`, with each repository's `config.toml` and `brief.md` in `.atelier/repositories/<name>/`.
- Settings are TOML files edited by hand. `atelier commit` refuses unknown settings and invalid values, naming the file and line.
- Worker provider, model and permission mode in the studio's `config.toml` are defaults that a repository can override.
- Refreshing leaves a checkout alone if it has uncommitted or untracked files, is on another branch, has its own commits or points at another project. The others are still refreshed, and the command fails.
- Tickets may name only registered repositories, and a GitHub project is registered once.
- The merge policy `watch` is refused until watches exist.
