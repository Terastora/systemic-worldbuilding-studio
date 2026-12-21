# ADR-0008: Scenarios in separate stores; explicit, reviewed promotion

**Status:** Accepted (owner approval 2026-12-21, issue #4)  
**Date:** 2026-12-21

## Context
Simulation results must never silently modify canon. See [proposal §12](../m0/architecture-proposal.md#12-scenario-isolation-and-promotion-into-canon).

## Decision
Each scenario is its own SQLite file holding configuration, assumptions, seed, a frozen canon snapshot, checkpoints, a causal event log and proposed changes. The simulation receives a read-only snapshot type and has no canon write path. Promotion is a canon-side service: the author reviews changes, which are written as `proposed` (or a chosen status) with scenario provenance, or into a new alternate timeline.

## Alternatives considered
Simulating inside an alternate timeline in the canon DB (risk of accidental canon writes, bloats canon); in-memory only (no save/compare/resume).

## Consequences
Isolation is testable by checksumming the canon file around scenario operations (M7 acceptance test).
