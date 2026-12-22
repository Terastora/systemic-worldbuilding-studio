# Contributing

This project is developed with AI assistance (Claude; Codex when available) under owner review. The rules below apply to every contributor, human or AI.

- **Workflow:** issue → branch `m<N>/<topic>` → PR using the template → CI green → reviews per [the review process](docs/process/review-process.md) → owner merges.
- **Decisions:** architectural changes need an ADR ([docs/adr](docs/adr/README.md)).
- **Evidence:** every claim of testing states its level: automated test, manual run, or static inspection only.
- **Scope:** follow the [roadmap](docs/roadmap.md) and the issue's acceptance criteria. Record limitations in `KNOWN_ISSUES.md` rather than shipping placeholders.
- **Non-negotiables:** no generative-AI features or required online services in the application; no network access in normal operation; nothing modifies canon without explicit author approval; no fictional setting is hard-coded.
- **Dependencies:** each new dependency gets a one-line justification in the PR (purpose, licence, maintenance status). CI refuses known vulnerabilities and licences outside the lists in [deny.toml](deny.toml) and [tools/check_npm_licences.mjs](tools/check_npm_licences.mjs); a PR that extends a list says why.
- **Changelog:** update `CHANGELOG.md` under *Unreleased* in every PR.
