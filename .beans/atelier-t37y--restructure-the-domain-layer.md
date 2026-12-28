---
# atelier-t37y
title: Restructure the domain layer
status: completed
type: task
priority: normal
created_at: 2026-12-28T14:21:23Z
updated_at: 2026-12-28T14:48:26Z
parent: atelier-s98w
---

The user sketched how domain types should be organized, in place of the ticket, workstream, document and id modules.

## Acceptance criteria

- [x] Domain types live in `domain`, one file per concept, side by side, without knowledge of how or where they are stored.
- [x] `storage`, beside `domain`, owns file formats, folders, the archive, locking and commits. Writes go through a `Change`.
- [x] Names don't repeat their module: `ticket::Id`, not `TicketId`.
- [x] Each type's behaviour sits directly under it, and the main type comes first.
- [x] `docs/code-style.md` states these rules.
- [x] Behaviour and file formats are unchanged.

## Notes

- `studio` keeps the rules and its public methods. The user wants to revisit its structure afterwards.
- The user plans further structural changes on the same branch.

## Summary of Changes

- `atelier-core` has three layers: `domain` (plain types), `storage` (files, folders, archive, locking and commits) and `studio` (rules).
- Every write to a studio's files goes through a `storage::change::Change`.
- A ticket's home, the inbox or a workstream, is part of `Ticket`. Whether it is archived follows from its status.
- Folders are named by exactly the id, which is stored nowhere else. The design spec says so.
- `docs/code-style.md` describes the layers and the naming rules.
