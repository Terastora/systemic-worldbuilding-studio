# ADR-0013: Archive format, open exports, and offline-first packaging

**Status:** Accepted (owner approval 2026-12-21, issue #4)  
**Date:** 2026-12-21

## Context
Full backup/restore, data portability, and installation without internet. See [proposal §14–15](../m0/architecture-proposal.md#14-backup-restoration-and-data-portability).

## Decision
`.swsarchive` ZIP with a manifest (format version, per-file SHA-256), a consistent database copy (online backup / `VACUUM INTO`), assets and optional scenarios. Restore verifies checksums, migrates a copy, and restores to a new location. Rolling automatic backups. Open exports: lossless JSON (documented schema), Markdown with front matter, CSV. Installers: NSIS/MSI (with offline WebView2), DMG, AppImage/deb/rpm, built in CI from M1. No automatic network access; updates are opt-in only.

## Alternatives considered
Proprietary binary format (violates data ownership); exporting Markdown only (lossy for typed and temporal data).

## Consequences
Format versioning and forward migrations are permanent obligations. Signing costs are decided under D11.
