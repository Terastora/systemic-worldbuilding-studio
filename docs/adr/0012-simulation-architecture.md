# ADR-0012: Deterministic modular simulation with causal logging

**Status:** Accepted (owner approval 2026-12-21, issue #4)  
**Date:** 2026-12-21

## Context
Optional emergent simulation, explainable and reproducible, scaling to large populations. See [proposal §10](../m0/architecture-proposal.md#10-modular-simulation-architecture). Implementation is not before M7.

## Decision
A separate crate with a fixed-step kernel; modules declare cadence and read/write sets and run in a fixed order. Data-oriented state; aggregate population groups (whose dimensions the author defines as data) plus individually modelled notable characters only. Utility-based decisions with recorded consideration scores. A counter-based RNG keyed by (seed, module, tick, entity) and a pure-Rust libm keep runs deterministic. Every consequential development is logged with its causes (a causal DAG). Missing data is excluded or replaced by recorded scenario assumptions, never by invented canon facts.

## Alternatives considered
Random event tables (explicitly rejected by the brief), per-inhabitant agents (does not scale), event-driven continuous-time simulation (harder determinism and explanation).

## Consequences
Determinism and isolation become CI tests in M7. Simulation stays removable without affecting the worldbuilding application.
