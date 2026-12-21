# ADR-0003: One SQLite database per universe folder

**Status:** Accepted (owner approval 2026-12-21, issue #4)  
**Date:** 2026-12-21

## Context
Data ownership, offline use, transactional integrity, flexible schemas, full-text search, graph and temporal queries. See [proposal §3](../m0/architecture-proposal.md#3-local-database).

## Decision
Each universe is a folder containing `universe.sqlite` (source of truth), content-addressed `assets/`, and `scenarios/` (simulation stores). SQLite is accessed through `rusqlite` with the bundled SQLite build (consistent version, FTS5 + JSON on all platforms), WAL mode, one writer plus a read pool. Complete JSON, Markdown and CSV exports and archives guarantee portability.

## Alternatives considered
- **Plain Markdown/YAML files as truth:** maximally portable, but needs a synchronised index for relationships, temporal facts and validation. Offered instead as a full export/import format.
- **Embedded graph DB (Kuzu):** archived in Oct 2025.
- **DuckDB:** analytical, poor for small transactional edits.
- **Server DBs:** violate zero-setup offline use.

## Consequences
Universes are isolated by construction. Indexing discipline matters: the M0 spike found two severe planner/indexing pitfalls, so the storage layer's tests include query-plan assertions.
