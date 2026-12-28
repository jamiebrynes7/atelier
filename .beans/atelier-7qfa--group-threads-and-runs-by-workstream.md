---
# atelier-7qfa
title: Group threads and runs by workstream
status: todo
type: task
priority: normal
created_at: 2026-12-28T11:58:13Z
updated_at: 2026-12-28T11:58:13Z
parent: atelier-s98w
blocked_by:
    - atelier-o3ct
    - atelier-ikmq
---

**Spec:** `docs/specs/2026-12-28-sidebar-design.md` — Layout; Labels; Architecture; Error handling

## What to build

The sidebar shows which threads serve which workstream, and which runs belong to each thread.

## Acceptance criteria

- [ ] Leasing a ticket moves the thread from Other agents to under its workstream, or under Inbox for an inbox ticket.
- [ ] Dispatching raises the thread's count. Clicking the count lists its runs, each with its ticket's title and its repository and host. Clicking a thread or a run opens its chat.
- [ ] Two threads in one workstream are listed separately under their Paseo titles, and renaming one in Paseo renames it here.
- [ ] A thread without a title takes the title of the first ticket it leases.
- [ ] Workstreams and threads are listed oldest first. A workstream without a live thread or an active run is not shown.
- [ ] A run whose thread is gone is listed directly under its workstream.
- [ ] Running and failed agents show the blue and red dots from the spec, and a failed run turns its thread's count red.
- [ ] While the CLI is failing, agents stay grouped by their labels, under the last known titles, or ids if there are none.
- [ ] One CLI query returns the open workstreams, leases, active runs and inbox count as JSON. With Paseo or GitHub unreachable it still answers from the files, and marks what it could not check.
- [ ] After a lease and a dispatch, the agents carry the labels listed in the spec.
