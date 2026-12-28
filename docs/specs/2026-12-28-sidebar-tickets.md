# Atelier sidebar: ticket breakdown

Spec: `docs/specs/2026-12-28-sidebar-design.md`. New tickets go under the existing epic
`atelier-s98w`, apart from ticket 1, which belongs to the dotfiles repository's own beans.

## New tickets

1. **Say what the user has to do in a status** (dotfiles) — Blocked by: none
   Delivers: an agent calls `set_status` with `needs_user`, and its status card shows it apart from
   `waiting_on`. The Stop hook's reminder names the new field. Statuses saved before still show.

2. **Replace Paseo's sidebar with Atelier's** — Blocked by: `atelier-u9ou` (capture)
   Delivers: selecting the Atelier view in Paseo lists every agent under "Other agents", and Inbox
   with its number of drafts, which updates when a ticket is added. If the CLI is missing or fails,
   its error shows on one line and the agents stay. The plugin builds from the flake, and CI checks
   it. This comes early because it proves the riskiest assumption: that a sidebar view can reach
   the plugin's server half.

3. **Group threads and runs by workstream** — Blocked by: 2, `atelier-ikmq` (dispatch)
   Delivers: leasing a ticket moves its thread under the workstream, and dispatching adds a run that
   expanding the thread shows, with repository and host. Covers the labels, inbox one-offs, several
   threads per workstream, several studios, and grouping while the CLI is failing.

4. **Show what needs the user, and keep the rest read** — Blocked by: 1, 3, `atelier-lz1j` (accept)
   Delivers: a thread's question, a worker's request, a permission prompt, an error and a stopped
   agent each appear under "Needs you" and clear as the spec says. An agent that finishes without
   needing the user no longer adds to Paseo's badge. Finished threads disappear. All dots work.

5. **Replace a thread that was archived mid-run** — Blocked by: `atelier-h9c9` (reconcile)
   Delivers: archive a thread whose worker is still running, run `atelier reconcile`, and a new
   thread with the same name holds its tickets and knows the state of each run. CLI only.

6. **Archive threads safely from the sidebar** — Blocked by: 4, 5
   Delivers: archiving a busy thread from its menu offers to hand over or stop its runs. Finished
   threads can be shown, and archived together. Archiving a workspace with active work warns first.
   Archiving a thread elsewhere starts its replacement at once.

## Changes to existing tickets

- **`atelier-v0hy` (board):** opens as a full-page screen from the sidebar instead of in the
  orchestrator workspace. Its criterion about building in the flake and CI moves to ticket 2, and it
  becomes blocked by ticket 2.
- **`atelier-h9c9` (reconcile):** drops the row that ticket 5 replaces. Until ticket 5 lands, it
  reports that finding and changes nothing.
- **`atelier-osof` (thread instructions):** its last criterion has a new thread take over by hand.
  With ticket 5, the replacement is automatic, so it becomes blocked by ticket 5.

## Questions

- Ticket 2 on its own is a plainer sidebar than Paseo's. Is it worth landing early to settle the
  risk, or should it be merged into ticket 3?
- Ticket 4 is the largest. Should clearing unread agents be its own ticket?
- Ticket 4 waits for `atelier-lz1j` only for the green "accepted" dot. Is that worth the wait, or
  should it depend on `atelier-1r9z` (reports) and leave the green dot to a later ticket?
