# ADR-0007: Canon status, timeline, perspective and provenance as independent axes

**Status:** Proposed. Pending owner approval (M0)  
**Date:** 2026-12-21

## Context
Distinguish draft from canon, objective truth from in-world claims, main history from alternate histories, and authored from imported or simulated facts. See [proposal §7](../m0/architecture-proposal.md#7-canonical-state-management-and-alternate-timelines).

## Decision
Every fact has `canon_status` (draft, proposed, canon, disputed, non_canon, archived, superseded), `timeline_id` (main or an alternate copy-on-write overlay with parent and divergence tick; overrides and tombstones), `perspective_id` (NULL = objective; else the in-world source claiming it) and `source_ref` (provenance). Validation findings are persisted with stable fingerprints so acknowledgements and overrides persist. Validation never modifies lore.

## Alternatives considered
"Alternate timeline" as a status value (conflates "which history" with "how settled"); full database copies per timeline (no shared edits, heavy).

## Consequences
Measured in the M0 spike: nested overlays and tombstones resolve correctly and canon rows are untouched; perspectives are excluded from objective queries.
