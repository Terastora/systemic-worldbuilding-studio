# ADR-0014: Independent review roles with subagent fallback

**Status:** Accepted (owner approval 2026-12-21, issue #4)  
**Date:** 2026-12-21

## Context
The brief asks for two independent review roles, Codex-1 (technical investigation, implementation help, verification) and Codex-2 (independent architectural review, QA, regression investigation), with a documented fallback if Codex is unavailable.

## Decision
The Codex CLI is **not installed** in the development environment (checked 2026-12-21: `codex: command not found`). Until it is available, independent Claude subagents fill the roles as described in [the review process](../process/review-process.md). Reviewer-2 starts from a fresh context with only the repository and the PR, not the author's reasoning. Each review is recorded in the PR with its evidence level.

## Alternatives considered
Self-review only (insufficient independence); blocking M0 on installing Codex (unnecessary).

## Consequences
Subagents share the author's underlying model, so their independence is weaker than a different tool's. This limitation is recorded in KNOWN_ISSUES.md. Switching to Codex later requires only updating the review process document.
