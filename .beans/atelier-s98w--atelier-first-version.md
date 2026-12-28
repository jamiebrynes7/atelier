---
# atelier-s98w
title: 'Atelier: first version'
status: todo
type: epic
priority: normal
created_at: 2026-12-27T23:51:01Z
updated_at: 2026-12-27T23:51:16Z
---

**North star:** Atelier is built with Atelier, from an orchestrator repository that uses it.

**Goal:** Run a workstream from ready tickets to merged PRs through Atelier, on one host.

**Milestones:**

1. *Tracks itself:* once capture (atelier-u9ou), triage (atelier-iofa), project repositories (atelier-vwfn) and the importer (atelier-b7xe) have landed, create the orchestrator repository, import these beans into it and delete this repository's beans directory. Never run both trackers.
2. *Builds itself:* as dispatch, reports, merging and the rest land, use each for the tickets that remain. Once the thread instructions (atelier-osof) have landed, a thread runs what is left.

**Spec:** docs/specs/2026-12-27-atelier-design.md

**Testing seam:** The CLI run against a temporary orchestrator repository, with fake `paseo` and `gh` executables on `PATH`. The board, importer and concurrency tests are named in their own tickets.

**Out of scope:** Watches, the `watch` merge policy and remote hosts (see Delivery in the spec). Atelier itself is the first pilot, ahead of the two the spec names (obelus and jamiebrynes.com), which follow once the tickets have landed.
