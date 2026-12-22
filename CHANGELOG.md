# Changelog

Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions will follow [Semantic Versioning](https://semver.org/) from the first release.

## [Unreleased]

### Added (M1)

- Entries (#9): New entry on category pages; Edit/Done turns the name, summary and body into fields in place, and the details panel into controls for every field kind, canon status, dates ("year N day D"), aliases and tags. Changes save about half a second after typing stops (and at once on Done or leaving the page), and retry if a save fails; values that break a field's rules are saved and flagged. The first edit in an alternate timeline creates that timeline's own version. Link fields open the linked entry. Archive and restore (an Archived fold on category pages); permanent deletion only of archived entries, after confirmation, refused with a list of what still refers to the entry. Entries get UUIDv7 ids; aliases are searchable and match the sidebar filter. A crash test kills a writer mid-save and checks nothing acknowledged is lost. Saves go one at a time, and leaving a field, closing the universe or closing the window saves first. Schema v3 adds partial indexes for the deletion check (older universes are backed up and upgraded on open). Design: `docs/superpowers/specs/2026-12-22-entries-design.md`.
- Custom entity types (#8): create, rename, re-parent (while empty) and delete (when empty, with no child types) types; fields of eight kinds (text, rich text, number, yes/no, date range, choice, link, links) with required, min/max, pattern, link target and searchable settings, inherited by child types. A three-column type editor with a live infobox preview; every change is reviewed with counts before it is applied, and key renames or removals migrate stored values in all timelines, assertions, field references and search indexes after a backup to `backups/pre-type-change-*.sqlite`. Attribute validation for the entry editor (#9). A placeholder plain-count calendar ("year N day D", days per year chosen at creation). Design: `docs/superpowers/specs/2026-12-22-entity-types-design.md`.
- App shell, direction C (vault-style navigation, codex-style articles): category sidebar with counts and a filter, tabbed articles, back and forward (buttons, Alt+Left/Right, mouse side buttons), a details panel with entered dates, attributes and Linked from, a timeline switcher, and a restyled start screen. Read-only until types and entries land (#8, #9). Design: `docs/superpowers/specs/2026-12-22-app-shell-design.md`.
- Walking skeleton (#5): `sws-core` (universe create/open, schema guard, change events), the `sws` CLI, and a Tauri 2 + React app with typed IPC (ts-rs) and minimal capabilities. Create puts each universe in its own folder named after it. CI builds installers on Windows, Linux and macOS. Light and dark themes (dark by default, choice remembered). WebView2 background networking disabled where launch flags allow.
- Universe management (#7): a start screen listing recent universes (unavailable folders shown with the reason), open, close, duplicate (independent copy, new id, entity ids kept), archive/unarchive (a flag inside the universe; nothing deleted), remove from list, and create blank or from another universe's structure (types and statuses, no entries).
- Production schema v2 (#6): the core data model (entities and per-timeline versions, typed temporal relationships, assertions, aliases, tags, references, extensible canon statuses, validation issues, full-text search) as a versioned migration. Older universes are backed up to `backups/` and upgraded on open. Full-row revision history on every table. One timeline-resolution function tested against the M0 reviewer cases and a property test; query-plan guards at 10k entities / 100k relationships.

### Changed
- ADR-0001 to ADR-0014 accepted after owner approval of D1–D19 (#4).
- D5 changed by owner: hybrid visual + Markdown editor (ADR-0015, supersedes ADR-0009's editor choice). Owner answers recorded: single user, Windows primary, no early import of existing settings, private/unlicensed.

### Added
- M0 architectural proposal, feasibility report, decisions for approval, provisional data model, component diagram, revised roadmap.
- ADR-0001 to ADR-0014 (ADR-0001 accepted; the rest proposed).
- Throwaway data-model feasibility spike (SQLite schema + 15 executable tests, including a target-scale timing smoke test). Revision 2 after independent review: identity/version model for alternate timelines, NULL-free interval dates, lineage-based overlay resolution, complete revision and search triggers, extensible canon statuses, code-driven graph traversal.
- Re-verification follow-up: participant visibility per timeline, interim blank-end rule, identity/alias delete logging, `from_hi <= to_hi` checks (17 spike tests).
- Independent review log (Reviewer-1 and Reviewer-2 as subagents standing in for Codex) and verification log.
- Repository governance: CI (spike tests on Ubuntu and Windows, relative-link check), PR and issue templates, contributing guide, review process, known-issues register.
