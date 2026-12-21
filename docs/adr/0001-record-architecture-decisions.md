# ADR-0001: Record architecture decisions

**Status:** Proposed. Becomes Accepted when the owner approves the M0 PR (it follows its own rule)
**Date:** 2026-12-21

## Context
The project is long-lived, built mostly with AI assistance and reviewed by one owner. Reasons behind decisions must survive individual sessions.

## Decision
Significant architectural decisions are recorded as numbered ADRs in `docs/adr/` using [the template](0000-template.md). An ADR is written as *Proposed*, and becomes *Accepted* only after owner approval in a PR. Accepted ADRs are never edited in substance. A change of mind is a new ADR that supersedes the old one.

## Consequences
Every PR that makes or changes an architectural decision includes or updates an ADR. Reviewers check that code agrees with the accepted ADRs.
