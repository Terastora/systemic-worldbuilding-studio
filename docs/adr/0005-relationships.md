# ADR-0005: First-class typed relationships, queried with SQL

**Status:** Accepted (owner approval 2026-12-21, issue #4)  
**Date:** 2026-12-21

## Context
Relationships are typed, directional, time-bounded, carry metadata, and must support indirect traversal and graph views. See [proposal §5](../m0/architecture-proposal.md#5-relationship-and-knowledge-graph-architecture).

## Decision
`relationship_type` (data: labels, direction, acyclicity, allowed types, metadata schema) and `relationship` rows (valid interval, strength, status, canon status, timeline, perspective, provenance, metadata). Hierarchies are acyclic relationship types. Traversal runs in the Rust core as breadth-first indexed point lookups (stable across SQLite versions). Recursive CTEs are used only for small bounded queries, and on-demand in-memory graphs serve heavier algorithms. Each relationship carries a `lineage_id` with one row per timeline version (ADR-0007). Visualisation uses Cytoscape.js; Sigma.js is reserved for very large overviews.

**Amended 2026-12-23 (#22, owner approval):** the chart of ties is drawn by the app itself on a canvas, not with Cytoscape.js. Its rings are the number of steps from the centre, so distance can be read off and the same ties always make the same picture; that takes no force layout and no dependency. Very large overviews stay open. Design: [relationship graph](../superpowers/specs/2026-12-23-relationship-graph-design.md).

## Alternatives considered
A dedicated graph database (niche, archived example: Kuzu); adjacency in JSON documents (no integrity, slow reverse lookups).

## Consequences
One store for all facts. Spike timings at 10k entities / 100k relationships: 2-hop neighbourhood 0.1–0.2 ms with code-driven traversal on SQLite 3.35 and 3.39. The recursive CTE took 0.3 ms on 3.35 but 11.8 ms on 3.39 (a Bloom filter over the whole table), which is why traversal lives in code.
