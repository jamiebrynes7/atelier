---
# atelier-1176
title: Show what a thread has in flight beside its chat
status: todo
type: task
priority: normal
created_at: 2026-12-28T10:44:09Z
updated_at: 2026-12-28T12:25:27Z
parent: atelier-s98w
blocked_by:
    - atelier-7qfa
    - atelier-uy5z
---

**Spec:** `docs/specs/2026-12-28-thread-panel-design.md` — Thread panel; Architecture; Error handling; To verify

## What to build

A panel to the right of the chat, in the Atelier Paseo plugin. Beside a thread's chat it shows the tickets that thread holds and, for each, what happened to it. Beside a worker's chat it shows the history of that worker's ticket.

## Acceptance criteria

- [ ] Focusing a thread's chat lists the tickets it holds, each with the sidebar's dot and its latest event as a subtitle. Focusing another chat switches the panel, and the other focus cases show what the spec's table says.
- [ ] Clicking a ticket opens its history in place and closes any other. Which one was open is remembered per thread. Rows don't move while one is open.
- [ ] Each event reads and opens what the spec's table says. The word "accepted" appears nowhere.
- [ ] Clicking a report shows its results, unmet criteria first with the reason. Clicking a met one shows its evidence. A probe shows its answer, recommendation and evidence.
- [ ] With more than five events, the last four show below a line that unfolds the rest. An earlier run is one event that unfolds its report.
- [ ] A new event appears without reloading, also when no command has recorded it yet.
- [ ] With GitHub or Paseo unreachable, recorded events show with a line saying newer ones may be missing. When the CLI fails, the panel keeps what it showed last, with the error.
- [ ] Right-click or long press on a ticket opens its file.
- [ ] It works on desktop and on a phone, in a dark and a light theme.

## Constraints

- The panel never writes to the studio.
- The history is one component, so the board can use it too.

## Notes

- Verify first that a panel in Paseo's Explorer sees which chat is focused. Paseo's documentation says so.
- The layout in the spec records the result of several mockup rounds with the user, who wants little text and no buttons.
