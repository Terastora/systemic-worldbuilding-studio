# Review Process

**Applies from:** M0. **Decision:** [ADR-0014](../adr/0014-review-process.md).

## Tool availability

| Tool | Status (checked 2026-12-21) | Consequence |
|---|---|---|
| Codex CLI | **Not installed** (`codex: command not found`) | Codex-1 and Codex-2 roles are filled by independent Claude subagents |
| Web search (research) | Failed during M0 | Library status verified via GitHub/npm/crates.io APIs instead |

When Codex becomes available, update this table and run the roles with Codex. No other process change is needed.

## Roles

| Role | Who (now) | Responsibilities | Inputs it receives |
|---|---|---|---|
| **Author** | Claude (main session) | Implements, writes tests, self-checks, opens the PR, fixes findings | Issue + accepted ADRs |
| **Reviewer-1 (Codex-1 role)** | Independent subagent | Technical verification: runs the tests, checks that claims in the PR are backed by evidence, probes edge cases, verifies acceptance criteria one by one | Repository at the PR head + the PR description |
| **Reviewer-2 (Codex-2 role)** | Independent subagent, fresh context | Architectural review and QA: conformance with ADRs, hidden coupling, regressions, data-safety and security risks, scope creep, missing tests | Repository + ADRs + PR. Deliberately **not** the author's working notes |
| **Owner** | Project owner | Approves decisions and merges | Everything above |

Limitation: subagents share the author's underlying model, so independence is weaker than with a different tool. Reviewer-2 always starts fresh to reduce shared blind spots.

## Pull request workflow

1. One issue → one branch (`m<N>/<short-topic>`) → one PR into `main`. No direct pushes to `main` after M0.
2. The PR uses the template: linked issue, acceptance criteria checklist, **evidence level for every claim**, ADR changes, known limitations.
3. CI must be green.
4. Reviewer-1 runs on every PR. Reviewer-2 runs on PRs that change architecture, the data model, storage, import/export, or anything security-relevant, and at the end of every milestone.
5. Findings are posted in the PR, then fixed or explicitly declined with a reason.
6. Update `CHANGELOG.md` and `KNOWN_ISSUES.md` in the same PR.
7. The owner merges. Claude never merges its own PRs.

## Evidence levels (mandatory wording)

| Level | Meaning |
|---|---|
| **Automated test** | Covered by a test that ran and passed in CI or locally (say which) |
| **Manual run** | Exercised by hand in the running application (state OS and steps) |
| **Static inspection** | Code or documentation was read; nothing was executed |

Never describe static inspection as testing. Placeholders are never reported as completed features.
