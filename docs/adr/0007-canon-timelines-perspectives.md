# ADR-0007: Canon status, timeline, perspective and provenance as independent axes

**Status:** Accepted (owner approval 2026-12-21, issue #4)  
**Date:** 2026-12-21

## Context
Distinguish draft from canon, objective truth from in-world claims, main history from alternate histories, and authored from imported or simulated facts. See [proposal §7](../m0/architecture-proposal.md#7-canonical-state-management-and-alternate-timelines).

## Decision
Every fact has:
- `canon_status`: an extensible status table with a `counts_as_fact` flag. Built-ins: draft, proposed, canon, disputed, non_canon, superseded. Archiving is a separate lifecycle flag (`archived_at`), so it never overwrites the status.
- `timeline_id`: main or an alternate copy-on-write overlay with an immutable parent and divergence tick.
- `perspective_id`: NULL = objective; else the in-world source claiming it.
- `source_ref`: provenance.

**Identity and resolution:** entities have a permanent identity row plus per-timeline version rows; relationships and assertions have a `lineage_id` plus per-timeline rows. A logical record resolves to its row in the nearest timeline of the chain; tombstones hide it. Inherited rows must possibly start before the divergence cutoff. Inherited facts keep their recorded end dates until overridden; a validation rule (info severity) lists such facts for review. A parent version that starts after a child's divergence is not visible in the child. Validation findings are persisted with stable fingerprints so acknowledgements and overrides persist. Validation never modifies lore.

## Alternatives considered
"Alternate timeline" as a status value (conflates "which history" with "how settled"); full database copies per timeline (no shared edits, heavy).

## Consequences
Verified by test in the M0 spike (revision 2): overlays for entities, relationships and assertions; nested timelines; tombstones; the reviewers' edge cases; timeline integrity; perspectives excluded from objective queries; canon rows untouched. The first spike's overlay query was wrong in several cases found by independent review, so this logic needs adversarial and property-based tests in M1.
