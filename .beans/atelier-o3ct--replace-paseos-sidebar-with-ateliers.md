---
# atelier-o3ct
title: Replace Paseo's sidebar with Atelier's
status: todo
type: task
created_at: 2026-12-28T11:58:12Z
updated_at: 2026-12-28T11:58:12Z
parent: atelier-s98w
---

**Spec:** `docs/specs/2026-12-28-sidebar-design.md` — Layout; Architecture; Error handling; To verify

## What to build

A Paseo plugin in this repository, forked from the user's beans plugin, with a sidebar view that can stand in for Paseo's own. It lists every agent, and shows how many drafts wait in each studio's inbox.

## Acceptance criteria

- [ ] With the Atelier view selected in Paseo's settings, every agent is listed under Other agents, which starts collapsed. Clicking one opens its chat.
- [ ] Which sections are expanded survives restarting the app.
- [ ] Inbox shows the number of drafts to triage, read through the CLI. Adding a ticket with the CLI changes it without reloading.
- [ ] Studios are found from the directories of Paseo's workspaces. With two, each has its own heading and count. With one, there is no heading.
- [ ] When the CLI is missing or fails, one line shows its error and the agents stay listed. When one of two studios fails, only that one shows an error.
- [ ] The plugin builds from this repository's flake, and CI runs its type check and tests.
- [ ] It works on desktop and on a phone, in a dark and a light theme.

## Notes

- Verify first that a sidebar view, which Paseo draws once for all hosts, can call the plugin's server half on the studio's host. If it can't, stop and ask the user, because the design depends on it.
- The plugin to fork is the beans plugin in the user's dotfiles checkout, which is read-only.
- The layout in the spec records the result of several mockup rounds with the user.
