---
# atelier-t37y
title: Restructure the domain layer
status: in-progress
type: task
created_at: 2026-12-28T14:21:23Z
updated_at: 2026-12-28T14:21:23Z
parent: atelier-s98w
---

The user sketched how domain types should be organized, in place of the ticket, workstream, document and id modules.

## Acceptance criteria

- [ ] Domain types live in `domain`, one file per concept, side by side, without knowledge of how or where they are stored.
- [ ] `storage`, beside `domain`, owns file formats, folders, the archive, locking and commits. Writes go through a `Change`.
- [ ] Names don't repeat their module: `ticket::Id`, not `TicketId`.
- [ ] Each type's behaviour sits directly under it, and the main type comes first.
- [ ] `docs/code-style.md` states these rules.
- [ ] Behaviour and file formats are unchanged.

## Notes

- `studio` keeps the rules and its public methods. The user wants to revisit its structure afterwards.
- The user plans further structural changes on the same branch.
