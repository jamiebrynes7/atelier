---
# atelier-gh4u
title: Show what needs the user, and keep the rest read
status: todo
type: task
priority: normal
created_at: 2026-12-28T11:58:13Z
updated_at: 2026-12-28T11:58:14Z
parent: atelier-s98w
blocked_by:
    - atelier-7qfa
    - atelier-lz1j
---

**Spec:** `docs/specs/2026-12-28-sidebar-design.md` — Who needs the user; Unread agents; Dots

## What to build

Needs you, at the top of the sidebar, lists everything an agent is blocked on. Agents that don't need the user no longer add to Paseo's badge.

## Acceptance criteria

- [ ] Each signal in the spec's table puts a row with the stated text under Needs you, with the workstream as a subtitle, and clears as the table says.
- [ ] Errors come first, then the longest waiting. Clicking a row opens the agent's chat. With nothing to show, the section is absent.
- [ ] A `waiting_on` that mentions the user, without `needs_user`, does not count as a request.
- [ ] A thread that said it is finished and holds no lease is hidden. One that said so while holding a lease shows as stopped without a request.
- [ ] A thread with a run or `atelier wait` in flight shows as waiting, not as stopped. So does a worker that has handed over.
- [ ] A thread's count turns yellow when one of its runs needs the user. An accepted ticket's run has a green dot.
- [ ] When an Atelier agent finishes a turn without needing the user, Paseo's badge does not grow. One that needs the user stays unread, and so does any agent Atelier doesn't know.

## Notes

- Also needs `needs_user` in the user's agent-status plugin, tracked as `dotfiles-ijhy` in the dotfiles repository. Beans can't record a blocker in another repository.
- Verify that `AskUserQuestion` arrives as a pending question with its text, and that clearing the unread state right after a turn isn't overwritten by Paseo.
