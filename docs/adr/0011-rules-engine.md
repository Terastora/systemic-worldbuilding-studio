# ADR-0011: Declarative rules with CEL expressions; scripting deferred

**Status:** Accepted (owner approval 2026-12-21, issue #4)  
**Date:** 2026-12-21

## Context
Calculated fields, user-defined validation and simulation dynamics need a rule language worldbuilders can manage safely. See [proposal §11](../m0/architecture-proposal.md#11-configurable-world-rules).

## Decision
Rules are data documents (scope, condition, constraint or effects). Expressions use CEL via `cel-rust` (non-Turing-complete, side-effect free, typed), wrapped behind an internal `Expression` interface. CEL comprehension macros iterate over collections, so evaluation has cost and size limits, especially for expressions from imported packages. Worldbuilders use a form-based builder that generates CEL; a raw editor is available. Sandboxed scripting (WASM via wasmtime with fuel limits) is an experimental M11+ option.

## Alternatives considered
JSON-Logic (verbose, untyped), Rhai/Lua as primary (Turing-complete; harder to analyse), custom DSL (maintenance).

## Consequences
`cel-rust` is pre-1.0 (0.16), so it is pinned and wrapped. Shared content packages can carry rules without executing arbitrary code.
