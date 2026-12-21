# ADR-0005: First-class typed relationships, queried with SQL

**Status:** Proposed. Pending owner approval (M0)  
**Date:** 2026-12-21

## Context
Relationships are typed, directional, time-bounded, carry metadata, and must support indirect traversal and graph views. See [proposal §5](../m0/architecture-proposal.md#5-relationship-and-knowledge-graph-architecture).

## Decision
`relationship_type` (data: labels, direction, acyclicity, allowed types, metadata schema) and `relationship` rows (valid interval, strength, status, canon status, timeline, perspective, provenance, metadata). Hierarchies are acyclic relationship types. Traversal uses bounded recursive CTEs with covering indexes, plus on-demand in-memory graphs for heavier algorithms. Visualisation uses Cytoscape.js; Sigma.js is reserved for very large overviews.

## Alternatives considered
A dedicated graph database (niche, archived example: Kuzu); adjacency in JSON documents (no integrity, slow reverse lookups).

## Consequences
One store for all facts. Measured: 0.3 ms for a 2-hop neighbourhood at 10k entities / 100k relationships.
