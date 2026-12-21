# ADR-0006: Interval dates on a universal tick; valid-time facts; revision log

**Status:** Accepted (owner approval 2026-12-21, issue #4)  
**Date:** 2026-12-21

## Context
Fictional calendars, uncertain dates, historical states, as-of views without reverting canon. See [proposal §6](../m0/architecture-proposal.md#6-historical-and-temporal-data).

## Decision
- Internal time is a signed int64 tick of one second (±292 billion years).
- Every date is an interval `[lo, hi]` in NOT NULL columns; the int64 extremes mean unbounded; "unknown" is a wide interval; `lo ≤ hi` is enforced.
- The author's entered form (calendar, text, precision) is stored next to the ticks. Ticks are authoritative for queries. Calendar edits list affected dates for the author to resolve (keep ticks or keep entered form); nothing is silently reinterpreted.
- M1 ships a placeholder "plain count" calendar (configurable year length) as an editable calendar definition.
- Facts (relationships, time-varying attribute assertions, entity existence, map features) carry valid intervals. As-of queries return *definite* and *possible* answers.
- Real-world change history is a separate append-only revision log.
- Calendars are data-defined conversions over ticks; label-only calendars cover irregular systems; relative ordering constraints cover undated history.

## Alternatives considered
Snapshots (storage blow-up, copy-forward edits), event sourcing for canon (awkward retroactive authoring; kept for simulation), per-universe tick units (conversion complexity for little gain).

## Consequences
All queries go through one temporal query layer. Continuity severity derives from interval semantics. Calendar conversion is exact only for rule-defined calendars (documented limitation). **One linear timeline per universe** (decision D18): time travel, differing time flows and cyclic time are represented through alternate timelines, perspectives and calendars, not modelled as physics.
