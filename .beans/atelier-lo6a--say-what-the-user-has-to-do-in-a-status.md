---
# atelier-lo6a
title: Say what the user has to do in a status
status: todo
type: task
created_at: 2026-12-28T12:31:20Z
updated_at: 2026-12-28T12:31:20Z
parent: atelier-s98w
---

**Spec:** `docs/specs/2026-12-28-sidebar-design.md` — Who needs the user; Delivery

## What to build

An agent can say in a structured way that it needs the user. `set_status` gains an optional `needs_user`, which says what the user has to do or decide, and `waiting_on` is then only for other things, such as CI. Atelier's sidebar reads the field, so nothing has to interpret text.

## Acceptance criteria

- [ ] An agent can call `set_status` with `needs_user`, of at most 60 characters, and the status card shows it distinctly from `waiting_on`.
- [ ] A call that sets more than one of `needs_user`, `waiting_on` and `archivable` is refused with an error naming the conflict.
- [ ] The tool description tells agents to use `needs_user` for the user and `waiting_on` only for anything else, and no longer suggests "you: ..." in `waiting_on`.
- [ ] The Stop hook's reminder names `needs_user`.

## Constraints

- Statuses saved before this change still load and show.

## Notes

- The work is in the agent-status plugin in the user's dotfiles repository, so its PR goes there. That repository is public: don't mention Atelier in it.
