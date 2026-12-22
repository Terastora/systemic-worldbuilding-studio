# Development Roadmap

**Status:** Revised during M0 (2026-12-21). Pending owner approval (decision D9 in [decisions-for-approval.md](m0/decisions-for-approval.md)).
Each milestone maps to a GitHub milestone; each work item is a GitHub issue with acceptance criteria.

## Priority classes

| Class | Meaning |
|---|---|
| **Essential** | Required for the application to fulfil its identity. Blocks the Worldbuilding 1.0 release. |
| **Recommended** | High value; planned, but can slip past 1.0 without breaking the product. |
| **Experimental** | Built behind clear module boundaries; may be reworked or dropped after evaluation. |
| **Aspirational** | Long-term ideas; not scheduled. |

## Changes from the provisional roadmap (and why)

1. **Temporal, canon and timeline columns exist from M1** (in the data model, even before their UI in M3). Retrofitting time into every table later would be the most expensive migration in the project.
2. **The rule expression engine arrives in M2 (calculated fields) and M3 (validation constraints)** instead of with simulation. This de-risks the rule framework early and gives the same engine to simulation in M7.
3. **Packaging and three-OS CI start in M1**, not M12. This surfaces WebView/installer problems while they are cheap to fix. macOS left CI on 2026-12-22 by the owner's choice (see D12).
4. **Content-package format v1 ships with templates (M4)**, because templates are useless if they cannot be shared. M11 extends it to rules and simulation configurations.
5. **A "Worldbuilding 1.0" release gate (R1) follows M6, and it includes M1–M6.** Maps (M5), templates, specialised tools and language/naming (M4) are part of 1.0, because the brief expects a complete worldbuilding tool after M6. Individual advanced items inside them may be classed Recommended. The simulation milestones cannot start until R1 ships, so they cannot delay the core product.
6. **Basic import pipeline moves into M6** (Markdown/Obsidian, CSV, JSON with preview/approval). Backup/restore and JSON export stay in M1.
7. **Chronicle reports from authored history** (no simulation needed) are a candidate for M6; full procedural reporting stays in M10.

## Effort estimates

Ranges are focused engineering weeks with AI-assisted development and one owner reviewing; they are assessments with wide uncertainty ([feasibility report](m0/feasibility-report.md)).

| Milestone | Class | Estimate |
|---|---|---|
| M1 Core foundation & walking skeleton | Essential | 6–8 wk |
| M2 Encyclopedia & relationships | Essential | 4–6 wk |
| M3 History, calendars & canon (may split into M3a temporal / M3b canon & validation) | Essential | 8–12 wk |
| M4 Templates & specialised tools (incl. languages/naming) | Essential (advanced language features Recommended) | 6–9 wk |
| M5 Maps | Essential (historical map states Recommended) | 4–6 wk |
| M6 Narrative Studio & import → **R1 Worldbuilding 1.0** | Essential | 5–8 wk |
| M7 Simulation Laboratory foundation | Experimental | 6–8 wk |
| M8 Foundational systemic modules | Experimental | 8–12 wk |
| M9 Advanced systemic modules | Experimental | 10–16+ wk |
| M10 Procedural historical reporting | Recommended | 3–5 wk |
| M11 Extensibility & content packages | Recommended / Experimental (scripting) | 4–6 wk |
| M12 Integration, optimisation, 2.0 release | Essential | 4–6 wk |

## Milestones

### M0: Research, architecture and feasibility *(this PR)*
**Exit criteria:** architectural proposal, provisional data model, component diagram, roadmap, feasibility report, ADRs, repository governance (CI, templates, changelog, known issues), GitHub milestones and issues; data-model spike passing in CI; owner approval of the decisions list.

### M1: Core foundation and walking skeleton *(Essential)*
Tauri + Rust core + React shell; universe create/open/close/duplicate/archive and universe templates; production schema as versioned migrations (identity/version split, lineage, interval columns, canon-status table, perspective); entity types with custom schemas (text, rich text, number, boolean, date, enum, reference, reference list) and a placeholder plain-count calendar; **schema evolution** (add/rename/remove field with previewed migration updating every dependent listed in the data model); entity CRUD with UUIDv7 ids; tags; full-text search; revision log with undo/redo; universe archive backup/restore; lossless JSON export; CLI (`validate`, `backup`, `restore`, `export`); workspace basics (themes, shortcuts, autosave, strings externalised, keyboard accessibility); CI builds and tests on Windows, Linux and macOS; installers built in CI.
**Acceptance (measurable):**
- Create a new entity category with 8 field types through the UI with no code change; entities of that type are created, edited, searched and exported.
- Renaming an entity leaves all references intact (automated test).
- Renaming and removing a field on a type with existing entities, assertions, an index and a calculated field migrates all of them after preview (automated test).
- Deleting a referenced entity is refused with a list of referrers (automated test).
- Backup → restore round-trip yields an identical logical export, i.e. JSON export equality (automated test).
- Universe with 10k entities / 100k relationships opens in < 2 s and searches in < 100 ms on the reference machine (benchmark in CI, numbers recorded).
- App starts and performs the above with networking disabled (manual check, documented).

### M2: Encyclopedia and relationship system *(Essential)*
Entity pages (overview, structured attributes, body, related entities, attachments, tags, notes, status, revision history view); measurement fields with universe-defined units; Markdown editor with `swu://entity/<id>` links, link autocomplete, backlinks; relationship types (data) with metadata and validity intervals; relationship editor; interactive graph view with filters/depth and saved presets; calculated fields via the rules engine; images/attachments.
**Acceptance:** links survive rename and appear as backlinks; graph preset "technology neighbourhood" shows prerequisites/applications to depth N; graph renders 500 nodes interactively on Windows and Linux (macOS best-effort per D12); calculated field recomputes on edit.

### M3: History, calendars and canon management *(Essential)*
Data-defined calendars (units, months, leap cycles, eras, display formats, label-only calendars); uncertain dates in the UI; time-varying attributes; "view universe as of date" (non-destructive); timeline view; alternate timelines (create, branch, override, compare); perspectives; canon status workflow; continuity validation framework with persisted issues (acknowledge/override) and built-in rule families; user-defined validation rules.
**Acceptance:** property tests for calendar round-trips (tick → date → tick) on Gregorian, 13-month/30-hour and two-era fixtures; definite vs possible as-of results match the spike semantics; alternate timeline edits never change canon rows (checksum test); each built-in validation family has positive and negative fixtures; an overridden warning stays overridden after revalidation.

### M4: Templates and specialised worldbuilding tools *(Essential; advanced language features Recommended)*
Editable built-in templates for the brief's 26 categories; civilisation, polity, organisation and character page layouts; family trees and succession views; language workspace (phonology, phonotactics, morphology, vocabulary, writing-system notes, dialects, example sentences); procedural name generator (weighted phonemes, syllable structures, affixes, per-category naming conventions, constraints) running locally and deterministically from a seed; content-package format v1 (templates, schemas, relationship types, naming profiles).
**Acceptance:** a universe can be created with none of the templates; name generator output is reproducible from a seed and satisfies its constraints (property tests); exporting and re-importing a package into another universe reproduces its types; key collisions are resolved explicitly (map, rename or skip).

### M5: Maps and geographical organisation *(Essential; historical map states Recommended)*
Map documents with imported images (local tiling of large images); markers/lines/regions bound to entities; user-defined layers; hierarchical drill-down; historical map states via valid time; alternate-timeline borders.
**Acceptance:** a map feature without an entity cannot be saved; deleting an entity with map features is handled by the reference rules; 20k-pixel image tiles and pans smoothly on Windows and Linux (macOS best-effort per D12); time slider shows the correct territorial owner per the as-of semantics.

### M6: Narrative Studio and import → R1 Worldbuilding 1.0 *(Essential)*
Manuscripts/chapters/scenes and other document kinds; entity mentions and dated references; contextual side panel; continuity hints (e.g. a character mentioned at a date outside their lifespan); document revision history; export (Markdown, HTML; PDF via print); import pipeline (Markdown/Obsidian vault, CSV, JSON) with preview, duplicate detection and approval; optional chronicle report from authored events. **R1 release:** packaging, signing per decision D11, user documentation, backup verification, security review of import paths.
**Acceptance:** import of a 1,000-note Obsidian vault previews, detects duplicates and commits only approved items; a continuity hint appears for an out-of-lifespan mention; R1 checklist complete with documented limitations.

### M7: Simulation Laboratory foundation *(Experimental)*
Scenario stores, frozen canon snapshots, deterministic kernel, module interface, seeded RNG, checkpoints, cancellation/progress, causal event log, run comparison, promotion review (to canon as `proposed`, or to a new alternate timeline).
**Acceptance:** canon database checksum unchanged by any scenario operation; identical seed + inputs → identical state hash across runs and OS; cancelling mid-run leaves a resumable checkpoint.

### M8: Foundational systemic modules *(Experimental)*
Demographics (aggregate populations), resources/economy, diplomacy, with explicit handling of missing data.
**Acceptance:** each module disables cleanly; every consequential event has a complete causal record; missing inputs produce recorded assumptions, never canon writes.

### M9: Advanced systemic modules *(Experimental)*
Politics/legitimacy/succession, notable-character agents (utility AI with recorded scores), military/logistics, technology diffusion, culture.

### M10: Procedural historical reporting *(Recommended)*
Template-based chronicles, scenario reports and causal explanations with seeded variation, grounded only in recorded data.

### M11: Extensibility and content packages *(Recommended; scripting Experimental)*
Package format v2 (rules, simulation configs, calendars, map layers, report templates); optional sandboxed scripting (WASM).

### M12: Integration, optimisation and 2.0 release *(Essential for 2.0)*
Performance work, usability, security review, documentation, release packaging.

## Aspirational (unscheduled)
Collaboration/sync, encryption at rest, procedural terrain, 3D globes, mobile companion, plugin marketplace.
