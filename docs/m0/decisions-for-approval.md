# Decisions Requiring Owner Approval

> **Outcome (2026-12-21):** the owner approved all recommended decisions D1–D19 (issue #4), then answered the owner questions:
> - **Users:** the owner alone. Consequences: D11 needs no code signing or update channel (unsigned local builds are fine); for D12, Windows is the primary platform, and Linux/macOS stay in CI as best-effort. (2026-12-22: the owner took macOS out of CI; it can be put back if the app is ever meant for Macs.)
> - **Writing (D5 changed):** a hybrid editor, visual rich text by default with Markdown shortcuts and an optional Markdown source mode, similar to Obsidian's Live Preview. Recorded in [ADR-0015](../adr/0015-hybrid-editor.md).
> - **Existing settings:** do not import Terraevallia or the Avallian Empire early. Generic fixtures only.
> - **Licence (D10):** not open-sourced now (possible but unlikely later). The repository has no licence, so all rights are reserved. It was private until 2026-12-22, when the owner made it public so CI runs within GitHub's free Actions allowance (the private allowance had run out).

**Date:** 2026-12-21 (revision 2, after independent review). No application code will be written until these are answered. Reply per item with **approve**, **choose alternative**, or **discuss**. Items are ordered by how much they constrain everything after them.

| # | Decision | Recommendation | Main alternative | Reversibility | ADR |
|---|---|---|---|---|---|
| D1 | Application architecture | **Tauri 2 desktop shell + Rust core library + TypeScript web UI** | Electron + the same Rust core via a native module (consistent rendering, bigger), or Electron + TypeScript everywhere | Costly after M2 (core language) | [0002](../adr/0002-application-architecture.md) |
| D2 | UI framework | **React 19 + Vite** | Svelte 5 (lighter, thinner widget ecosystem) | Costly after M2 | [0002](../adr/0002-application-architecture.md) |
| D3 | Source of truth | **One SQLite database per universe folder**, with complete JSON/Markdown/CSV export and import | Plain Markdown/YAML files as truth with an SQLite index (Obsidian-style) | Very costly later | [0003](../adr/0003-storage-sqlite-per-universe.md) |
| D4 | Entity model and ids | **Fixed core tables + JSON attributes validated by user-defined type schemas; UUIDv7 text ids; built-in categories are editable templates** | EAV tables | Very costly later | [0004](../adr/0004-entity-model.md) |
| D5 | Text editing | **Markdown storage with `swu://entity/<id>` links; CodeMirror 6 live-preview editor** for the encyclopedia; revisit WYSIWYG for the Narrative Studio in M6 | TipTap 3 WYSIWYG everywhere (friendlier, not lossless for Markdown) | Editor swappable; storage format costly | [0009](../adr/0009-markdown-and-editor.md) |
| D6 | Time model | **int64 one-second ticks; all dates are uncertainty intervals; valid-time facts + revision log; calendars are data** | Per-universe tick unit; or event sourcing for canon | Very costly later | [0006](../adr/0006-temporal-model.md) |
| D7 | Rule/expression language | **CEL (non-Turing-complete) behind an internal interface, with a form-based rule builder**; scripting deferred (WASM sandbox, M11+) | Rhai or Lua as primary language | Moderate | [0011](../adr/0011-rules-engine.md) |
| D8 | Canon model | **Canon status, timeline, perspective and provenance as four independent axes**; "alternate timeline" expressed by timeline membership rather than as a status value | Keep "alternate timeline" as a status value | Moderate | [0007](../adr/0007-canon-timelines-perspectives.md) |
| D9 | Roadmap | **Revised roadmap** (time/canon columns and schema evolution in M1, rules engine in M2/M3, packaging from M1, R1 = M1–M6 including maps and language tools, before any simulation) | Original M0–M12 order | Easy | [roadmap](../roadmap.md) |
| D10 | Repository visibility and licence | Repository created **private**. **Licence: owner's choice.** Options: GPL-3.0 (keeps derivatives open), MPL-2.0 (file-level copyleft), MIT/Apache-2.0 (permissive), or proprietary/source-available | — | Visibility easy; licence hard after outside contributions | — |
| D11 | Distribution | Unsigned builds for development; **decide before R1** whether to pay for Windows signing and the Apple Developer Program; **no automatic update checks** (opt-in only, if any) | Signed + opt-in auto-update from R1 | Easy | [0013](../adr/0013-portability-and-packaging.md) |
| D12 | Target platforms at R1 | **Windows and Linux fully supported; macOS supported but best-effort** until signing (D11) is decided | All three equal from R1 | Easy | — |
| D13 | Review roles | Codex is not installed here. **Independent subagents act as Codex-1 and Codex-2**, as documented in the review process. Switch to Codex if you install and authorise it. | Install Codex CLI and run the roles with it | Easy | [0014](../adr/0014-review-process.md) |
| D14 | Maps | **OpenLayers** with pixel-space maps and entity-bound features | Leaflet (simpler; 2.0 in long beta) | Moderate (behind a map interface) | [0010](../adr/0010-maps-openlayers.md) |
| D15 | Identity across timelines | **Permanent entity identity + per-timeline versions; lineage ids for relationships/values**; inherited facts keep recorded end dates until overridden | Separate database copy per timeline; or truncate inherited facts at the divergence point | Very costly later | [0007](../adr/0007-canon-timelines-perspectives.md) |
| D16 | Date storage | **Tick intervals authoritative for queries + author's entered form and calendar kept**; calendar edits list affected dates for the author to resolve | Entered form authoritative, ticks derived (re-computed on calendar change) | Costly later | [0006](../adr/0006-temporal-model.md) |
| D17 | Canon statuses | **Statuses are an extensible table with a "counts as fact" flag; Archived is a lifecycle flag, not a status** | Fixed list of statuses including Archived | Moderate | [0007](../adr/0007-canon-timelines-perspectives.md) |
| D18 | Time model limits | **Accept one linear timeline per universe** (time travel, differing time flows and cyclic time represented through timelines, perspectives and calendars, not as physics) | Multiple time axes per universe (much more complex) | Very costly later | [0006](../adr/0006-temporal-model.md) |
| D19 | UI language and accessibility | **English UI with externalised strings from M1; keyboard and screen-reader accessibility as acceptance criteria** | Translations from R1 | Easy | — |

## Questions only you can answer (they change what gets built)

1. **Who besides you will use it?** If other people will receive it, signing, installers and onboarding (D11, D12) move up. If it is primarily your own tool, they can wait.
2. **How do you prefer to write?** Markdown-aware source editing (like Obsidian) or a word-processor feel? This decides D5 for the Narrative Studio.
3. **Do you want your settings (Terraevallia, the Avallian Empire) imported early as test universes?** If yes, tell me where the material lives and its format. It will be used as fixtures only and never as built-in content.
4. **Licence (D10).** Do you intend to open-source the project?
