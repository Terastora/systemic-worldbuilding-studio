# ADR-0006: Interval dates on a universal tick; valid-time facts; revision log

**Status:** Proposed. Pending owner approval (M0)  
**Date:** 2026-12-21

## Context
Fictional calendars, uncertain dates, historical states, as-of views without reverting canon. See [proposal §6](../m0/architecture-proposal.md#6-historical-and-temporal-data).

## Decision
- Internal time is a signed int64 tick of one second (±292 billion years).
- Every date is an interval `[lo, hi]`; `NULL` = unbounded.
- Facts (relationships, time-varying attribute assertions, entity existence, map features) carry valid intervals. As-of queries return *definite* and *possible* answers.
- Real-world change history is a separate append-only revision log.
- Calendars are data-defined conversions over ticks; label-only calendars cover irregular systems; relative ordering constraints cover undated history.

## Alternatives considered
Snapshots (storage blow-up, copy-forward edits), event sourcing for canon (awkward retroactive authoring; kept for simulation), per-universe tick units (conversion complexity for little gain).

## Consequences
All queries go through one temporal query layer. Continuity severity derives from interval semantics. Calendar conversion is exact only for rule-defined calendars (documented limitation).
