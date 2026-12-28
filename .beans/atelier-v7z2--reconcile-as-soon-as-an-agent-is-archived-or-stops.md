---
# atelier-v7z2
title: Reconcile as soon as a worker stops
status: draft
type: feature
priority: normal
created_at: 2026-12-28T10:44:09Z
updated_at: 2026-12-28T10:48:35Z
---

The Paseo plugin runs `atelier reconcile` when a thread is archived or a worker stops, instead of waiting for the next manual run. The CLI must keep working without the plugin.

## Scope

Reconciling when a thread is archived is part of the sidebar design (docs/specs/2026-12-28-sidebar-design.md). This bean covers only workers that stop.
