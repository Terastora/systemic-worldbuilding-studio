# ADR-0004: JSON attributes validated by user-defined type schemas; UUIDv7 ids

**Status:** Accepted (owner approval 2026-12-21, issue #4)  
**Date:** 2026-12-21

## Context
Users must create new categories and fields without code or DDL changes; references must survive renames. See [proposal §4](../m0/architecture-proposal.md#4-extensible-entity-schemas-and-persistent-identifiers) and the [data model](../architecture/data-model.md).

## Decision
- Fixed core tables. Each entity stores its attributes as a JSON document validated against its type's schema (stored as data, versioned, with optional inheritance).
- Searchable/sortable fields get expression indexes created on demand.
- Reference fields and body links are mirrored into a `reference` table with real foreign keys.
- Ids are UUIDv7 strings, permanent and never derived from names.
- **Identity is separate from state:** `entity` holds the permanent identity that all references point to; `entity_version` holds the state per timeline (copy-on-write). See ADR-0007 for resolution.
- Built-in categories ship as editable templates, never hard-coded types.
- Schema changes go through declarative, previewed migrations recorded with schema versions.

## Alternatives considered
Dynamic DDL (forbidden by the brief), EAV (slow, weakly typed), integer ids (unsafe for merging packages and universes), BLOB UUIDs (smaller but unreadable in exports).

## Consequences
Validation lives in the core, not the database. Field-level queries depend on expression indexes. Migration tooling is a first-class M1/M3 deliverable.
