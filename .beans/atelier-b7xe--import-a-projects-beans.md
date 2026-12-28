---
# atelier-b7xe
title: Import a project's beans
status: completed
type: task
priority: high
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-28T15:23:13Z
parent: atelier-s98w
blocked_by:
    - atelier-iofa
    - atelier-vwfn
---

**Spec:** `docs/specs/2026-12-27-atelier-design.md` — Delivery; Testing seams

## What to build

One command brings a project's beans into the orchestrator repository, so that the project can drop its own tracker. It can be previewed first, and reports how everything was mapped.

## Acceptance criteria

- [x] Epics become workstreams with their old ids, `open` unless they were completed or scrapped.
- [x] Each other bean becomes a ticket with its old id, body, blockers and priority, its type and tags as labels, and the project as its repository.
- [x] A bean goes into the workstream of its nearest epic ancestor. With none, or if it is open and that epic is closed, it goes into the inbox. A parent that isn't an epic is noted in the body.
- [x] Open checkboxes under an open bean's "Acceptance criteria" heading become the ticket's criteria and leave the body. A section with anything else stays, and the summary names the ticket.
- [x] Completed beans are archived as `done` and scrapped ones as `scrapped`. All others become `draft`.
- [x] Priority `critical` becomes `high`, and `deferred` becomes `low`.
- [x] A preview prints the same summary and writes nothing.
- [x] Importing the same project twice adds nothing the second time. An id that already belongs to something else stops the import before anything is written.
- [x] A bean that can't be read is named, and stops the import before anything is written.
- [x] Tests cover copies of real beans directories from at least two projects, including obelus. For each, the counts in the summary match the source.
- [x] The history of each imported ticket starts with an imported event (see `docs/specs/2026-12-28-thread-panel-design.md`).

## Constraints

- The source project is never modified. Deleting its `.beans` directory is left to the user.

## Notes

- Atelier's own beans are the first real import, so this ticket lets Atelier track itself. Nothing beyond its blockers is needed for that.
- In the six existing beans repositories no epic sits under another. Stop with a clear message if one does.
- Treat the obelus checkout, and every other project checkout, as read-only, and test on copies. This repository is private, but don't commit another project's beans as fixtures without asking the user.

## Summary of Changes

- `atelier repository import <name>` adds the beans in a registered repository's checkout to the studio in one commit. `--preview` prints the same summary and writes nothing.
- Criteria of open beans move from the body to the ticket's fields when they are only open checkboxes.
- Links that no field can hold are noted under "From beans" in the body: blockers that are epics or missing, an epic's own blockers, and parents that aren't the ticket's workstream.
- The imported event names the repository, so a second import adds only new beans, and another project's tickets with the same ids stop it.
- An ignored test imports copies of the projects named in `ATELIER_BEANS_PROJECTS`. It passed for obelus, dotfiles, nimbus, sys-enterprise and atelier. Their beans are not committed as fixtures.
