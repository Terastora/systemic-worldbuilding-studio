# Architecture Decision Records

See [ADR-0001](0001-record-architecture-decisions.md) for the process and [the template](0000-template.md).

| ADR | Title | Status |
|---|---|---|
| [0001](0001-record-architecture-decisions.md) | Record architecture decisions | Accepted |
| [0002](0002-application-architecture.md) | Tauri 2 shell, Rust core, TypeScript/React UI | Accepted |
| [0003](0003-storage-sqlite-per-universe.md) | One SQLite database per universe folder | Accepted |
| [0004](0004-entity-model.md) | JSON attributes validated by user-defined type schemas; UUIDv7 ids | Accepted |
| [0005](0005-relationships.md) | First-class typed relationships, queried with SQL | Accepted |
| [0006](0006-temporal-model.md) | Interval dates on a universal tick; valid-time facts; revision log | Accepted |
| [0007](0007-canon-timelines-perspectives.md) | Canon status, timeline, perspective and provenance as independent axes | Accepted |
| [0008](0008-scenario-isolation.md) | Scenarios in separate stores; explicit, reviewed promotion | Accepted |
| [0009](0009-markdown-and-editor.md) | Markdown storage with id links; CodeMirror 6 editor | Accepted |
| [0010](0010-maps-openlayers.md) | OpenLayers pixel-space maps with entity-bound features | Accepted |
| [0011](0011-rules-engine.md) | Declarative rules with CEL expressions; scripting deferred | Accepted |
| [0012](0012-simulation-architecture.md) | Deterministic modular simulation with causal logging | Accepted |
| [0013](0013-portability-and-packaging.md) | Archive format, open exports, and offline-first packaging | Accepted |
| [0015](0015-hybrid-editor.md) | Hybrid visual + Markdown editor (supersedes ADR-0009's editor choice) | Accepted |
| [0014](0014-review-process.md) | Independent review roles with subagent fallback | Accepted |
