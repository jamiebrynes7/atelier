---
# atelier-nhmi
title: Let workers report through a tool instead of JSON in chat
status: draft
type: feature
priority: low
created_at: 2026-12-28T10:44:09Z
updated_at: 2026-12-28T10:44:09Z
---

Workers would call a tool that validates the report and returns errors at once.

Deferred: reports stay as JSON in chat for now. Reconsider when remote hosts are added, because the tool needs the plugin on every host that runs workers, and reports must still get back to the orchestrator host.
