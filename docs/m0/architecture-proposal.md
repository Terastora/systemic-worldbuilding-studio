# M0 Architectural Proposal

**Status:** Proposed (revision 2, after independent review: [review log](review-log.md)). Awaiting owner approval ([decisions-for-approval.md](decisions-for-approval.md)).
**Date:** 2026-12-21
**Scope:** The 18 investigation topics from the M0 assignment. Each section compares viable alternatives, gives a recommendation and states its trade-offs. Formal decisions are recorded as ADRs in [docs/adr](../adr/README.md).

Related: [feasibility report](feasibility-report.md) · [data model](../architecture/data-model.md) · [components](../architecture/components.md) · [roadmap](../roadmap.md)

## Evidence levels used in this document

- **Verified by test**: asserted by an automated test in the M0 spike ([spikes/m0-data-model](../../spikes/m0-data-model/README.md)). Timings are from that spike (in-memory SQLite on one Windows machine, SQLite 3.35.5 and 3.39.4).
- **Verified status**: project status/versions checked on 2026-12-21 against GitHub, npm and crates.io APIs ([verification log](verification-log.md)).
- **Prior knowledge**: recalled, not re-checked in M0 (for example prices and platform defaults). Re-verify before relying on it.
- **Assessment**: engineering judgement, not executed. Most of this document is assessment; nothing here has been tested in a running application, because no application exists yet.

Web search was unavailable during M0 research (see [KNOWN_ISSUES.md](../../KNOWN_ISSUES.md)), so library comparisons rely on the registry checks above plus prior knowledge. Re-verify anything decision-critical when it is first used.

## Guiding principles (derived from the brief)

1. **The worldbuilding core stands alone.** Simulation is a separate subsystem that reads canon and writes only to scenario storage.
2. **Data outlives the application.** Storage is documented, open (SQLite + JSON + Markdown) and exportable in full.
3. **New fictional concepts are data, not code.** No DDL, no recompilation to add a category, field, relationship type, calendar or rule.
4. **Nothing changes canon implicitly.** Validation reports, simulation proposes, import previews; the author approves.
5. **Time and uncertainty are first-class.** Every fact can be dated, every date can be uncertain, every fact has a canon status, a timeline and optionally an in-world perspective.
6. **Offline and private by default.** No network access is needed or made in normal operation.

---

## 1. Application architecture

| Option | Strengths | Weaknesses |
|---|---|---|
| **A. Tauri 2 shell + Rust core + web UI** | Small installers (typically ~10–20 MB); core is a plain Rust library that is testable headless and reusable by a CLI; memory safety; good performance for validation and simulation; capability-based IPC permissions | Three different system WebViews (WebView2 / WKWebView / WebKitGTK) with rendering and performance differences, weakest on Linux; two languages; Tauri 3 is in alpha (`tauri 3.0.0-alpha.7`, Dec 2026), so a major migration is likely during the project |
| **B. Electron + TypeScript everywhere** | One language; identical Chromium everywhere (predictable canvas/WebGL for maps); largest ecosystem; Obsidian proves the model | ~100+ MB installers, high memory; Node core is less suitable for CPU-heavy simulation (needs worker threads/WASM); larger security surface (Node in main process); frequent Chromium security updates to track (Electron 45 current) |
| B2. Electron + the same Rust core (via a native Node module, e.g. napi-rs) | Keeps the UI-independent Rust core *and* consistent Chromium rendering; simulation performance equal to A | Electron's footprint and Chromium update cadence; native-module build complexity per OS and Electron version; three runtimes (Rust, Node, Chromium) |
| C. Local web server + system browser | Simplest deployment; any browser | Not a desktop app (no file associations, tray, native dialogs); localhost port and auth issues; browser tab lifecycle is fragile for autosave |
| D. Native GUI (Qt/C++, Avalonia/.NET, Rust egui/Slint/iced) | Best native feel/performance | Rich-text editing, graph visualisation and interactive maps are far weaker or must be built; much higher UI cost; fewer contributors and AI-assist training data for these toolkits |

**Recommendation: A (Tauri 2 + Rust core + TypeScript web UI).** The decisive factors are a UI-independent core (data integrity, validation, import/export and simulation all live in a library with a CLI, so they can be tested without a UI) and footprint. **B2 is the planned fallback**: it keeps the same Rust core and swaps only the shell, so the main cost of choosing A is limited to the shell layer if WebView problems appear. B2 becomes the better option if Linux WebKitGTK problems turn out to block the map or graph views. B (TypeScript core) is viable but gives up the Rust core's strengths. The M1 walking skeleton is deliberately designed to expose that risk early (map and graph prototypes on all three OS in M1/M2).

Mitigations for A: keep the IPC surface thin and typed (generate TypeScript types from Rust, e.g. `specta`/`ts-rs`); avoid bleeding-edge web APIs; CI builds on Windows, Linux and macOS from M1; track Tauri 3 but do not adopt an alpha.

## 2. Frontend and backend technologies

**Backend (core): Rust**, `rusqlite` with the bundled SQLite (consistent SQLite version and FTS5/JSON on every platform; `rusqlite 0.44`, SQLite 3.55 current), `serde_json` for documents, `uuid` (v7), `thiserror`/`anyhow` for errors.
Alternatives: `sqlx` offers async and compile-time-checked queries, but async adds nothing to a single-user embedded database, and its compile-time checks are less useful when most schema lives in JSON.

**Frontend: TypeScript + React 19 + Vite.**

| Option | For | Against |
|---|---|---|
| **React** | Deepest ecosystem for what this app needs: editors (CodeMirror/TipTap wrappers), docking layouts, virtualised lists/tables, graph and map bindings; most contributors | Heavier runtime than Svelte; more boilerplate |
| Svelte 5 | Smaller, faster, less code | Thinner ecosystem for docking layouts, data grids, editor integrations |
| SolidJS / Vue | Good performance (Solid) / mature (Vue) | Smaller ecosystem than React for the specific widgets needed |

Rationale is ecosystem coverage for complex widgets, not familiarity. Candidate supporting libraries (each to be confirmed by a small spike when first needed, not adopted wholesale now): TanStack Query (core-data cache invalidated by core change events), TanStack Virtual/Table (large lists), a docking layout library (e.g. dockview), Zustand (UI state).

## 3. Local database

| Option | Verdict |
|---|---|
| **SQLite (one database file per universe)** | **Recommended.** Transactional, single file, zero administration, FTS5 full-text search, JSON functions, recursive CTEs for graph traversal, expression and partial indexes, online backup API. It is also a recommended archival format of the US Library of Congress, which supports the data-ownership goal. |
| Plain Markdown/YAML files as source of truth (Obsidian-style vault) | Maximum portability and git-friendliness, but typed relationships with metadata, temporal facts, validation and fast queries all need a database index anyway, which creates two sources of truth to keep in sync. Offered instead as a **complete export/import format**. |
| DuckDB | Excellent for analytics (could serve simulation reports later); poor fit for many small transactional edits. |
| Embedded graph DB (e.g. Kuzu) | Kuzu was **archived in Oct 2025** (verified status). That shows the risk of depending on a niche embedded database for core storage. Graph needs are met by SQL plus in-memory traversal. |
| Server databases (PostgreSQL, Neo4j) | Violates zero-setup offline desktop use. |
| Dolt / CRDTs (Automerge) | Versioning/collaboration machinery not needed for single-author local use; revisit only if sync/collaboration becomes a goal. |

**Spike timings:** point queries ≤0.3 ms and a whole-world alternate-timeline snapshot in 15–18 ms at 10k entities / 100k relationships / 50k time-varying values (in-memory, SQLite 3.35.5 and 3.39.4). The spike also exposed planner behaviour that differs between SQLite versions; see §13.

## 4. Extensible entity schemas and persistent identifiers

| Option | Verdict |
|---|---|
| Dynamic DDL (a table or column per user type/field) | Rejected by the brief; migrations become schema surgery on user data. |
| Entity-Attribute-Value tables | Fully flexible but slow, verbose queries, weak typing, painful exports. |
| **Fixed core tables + JSON attribute document per entity, validated against a user-defined type schema stored as data** | **Recommended.** |

Design ([data model](../architecture/data-model.md)):

- `entity_type` rows hold a **type schema** (JSON): fields with type (text, rich text, number, measurement with unit, boolean, date, enum, reference, reference list, attachment, calculated), validation rules, defaults, display hints, and an optional parent type for inheritance.
- Each `entity` row stores its timeless/default attribute values as a JSON document, plus the `schema_version` it conforms to.
- **Indexing on demand:** when a field is marked searchable or sortable, the core creates an expression index on `json_extract(attributes, '$.field')`. This is verified by test in the spike.
- **References inside attributes** (reference fields) are mirrored into a `reference` table with a real foreign key. This gives backlinks and referential integrity for JSON data, and blocks hard deletes of referenced entities whatever the source (verified by test).
- **Calculated fields** are evaluated by the rule expression engine (§11) and are never stored as canonical values.
- **Schema evolution:** type schemas are versioned. A schema change produces a declarative migration (add/rename/remove field, change type with a conversion, split/merge enum values). The user previews the migration and then applies it in one transaction. Entities record the schema version they satisfy, so old data is never misread.
- **Identity vs version:** the permanent identity (`entity`) is separate from per-timeline state (`entity_version`), so every reference stays valid in every alternate timeline (see §7 and the [data model](../architecture/data-model.md#identity-vs-version-alternate-timelines)).
- **Built-in categories** (characters, species, polities, planets...) are shipped as **editable templates**, not hard-coded types. A universe with no planets simply never instantiates that template.

**Identifiers:** **UUIDv7** strings. They are globally unique (safe for merging imported packages and universes), time-ordered (index-friendly) and never derived from names. Names, slugs and paths are display attributes; renaming or moving an entity changes nothing that references it (verified by test). Text storage over 16-byte BLOBs is chosen for readability in exports and debugging; the size cost is negligible at the target scale.

## 5. Relationship and knowledge-graph architecture

- `relationship_type` rows (data): forward/inverse labels ("rules"/"ruled by"), directedness, allowed source/target types, acyclicity (for descent, containment, prerequisites), and a metadata schema.
- `relationship` rows: typed, directional edges with valid-time interval (uncertain bounds), strength, status, canon status, timeline, optional perspective, provenance (`source_ref`) and JSON metadata.
- **Hierarchies** (geographic containment, organisational structure, star system → planet) are relationship types flagged hierarchical/acyclic. They are not a separate tree, so one entity can sit in several hierarchies.
- **Queries:** graph traversal ("indirect relationships within N steps") runs **in the Rust core as breadth-first indexed lookups**: 0.1–0.2 ms for a 2-hop neighbourhood at target scale on both SQLite versions tested. Recursive SQL was 0.3 ms on SQLite 3.35 but 11.8 ms on 3.39, because the newer planner builds a Bloom filter over the whole table on every call, so it is kept for small bounded queries only. Richer algorithms (shortest paths, centrality) use an in-memory graph built on demand (`petgraph`). No separate graph database.
- **Visualisation:** Cytoscape.js (MIT, 3.35, active) for interactive ego-graphs with filters, depth control and layouts. Sigma.js 4 + graphology (WebGL) is the option if whole-universe overviews with tens of thousands of nodes are wanted later.
- The "select a technology, see inventor, prerequisites, applications, organisations, civilisations" view is a **graph query preset**: a saved set of relationship types and depths. It is data, not code.

## 6. Historical and temporal data

Alternatives evaluated:

| Approach | Verdict |
|---|---|
| Full snapshots per date | Simple reads; storage explodes, edits to the past must be copied forward. Rejected as primary model. |
| Event sourcing as the source of truth (state = replay of events) | Elegant for simulation; awkward for authors, who edit facts directly and retroactively. Replay cost grows with history. Rejected for canon; **used inside the simulation** (§10). |
| Temporal database extensions (SQL:2011 system/application time) | Not available in SQLite; would tie the design to a server DB. |
| **Valid-time intervals on facts + append-only revision log (bitemporal-lite)** | **Recommended.** |

Design:

- **Internal time** is a signed 64-bit **tick of one second** on the universe's own timeline. That gives a ±292-billion-year range, enough for cosmology as well as daily detail. Calendars are conversions to and from ticks (data-defined), so a universe with 30-hour days or 13 months needs no code change.
- **Every date is an interval** `[lo, hi]`. "Year 1204" is a year-wide interval, "around 1200" a wider one, an exact moment has `lo = hi`. Unknown bounds are `NULL` = unbounded.
- **Date bounds are never NULL.** The int64 extremes mean "unbounded", and "unknown" is a wide interval. The first spike used NULL for both meanings and produced contradictory answers.
- **Two answers to every historical question**: *definite* (true under every reading of the uncertain dates) and *possible* (true under some reading). Definite always implies possible (verified by test, including a randomised test). This also gives continuity validation its severity model (§7).
- **The author's entered form is kept** with each date (calendar, original text, precision). If a calendar definition changes later, affected dates are listed for the author to resolve, never silently reinterpreted ([data model](../architecture/data-model.md#time)).
- **Time-varying attributes** are `assertion` rows (entity, field, value, valid interval, canon status, timeline, perspective, source). The entity's own JSON holds timeless/default values. "As of date T" merges defaults with the assertions valid at T, without rewriting anything (verified by test, including per-timeline overrides).
- **Entities have existence intervals** (birth/death, founding/dissolution, event span).
- **Historical events are entities** (type `event` from a template) linked to participants, locations, causes and consequences via relationships. That keeps one graph and one search index.
- **Revision history (real-world "transaction time")** is an append-only `revision` table holding the full row state for every insert, real update and delete. Cascaded deletes are included and no-op updates are skipped (verified by test for entity versions and assertions). It answers "what did I change last Tuesday", and a hard-deleted record can be reconstructed from it; the restore operation itself is M1 work. It is deliberately separate from fictional valid time.
- **Calendars:** a data-defined calendar model (units, month lists, cycle-based leap rules, eras with epoch offsets, display formats). Multiple calendars per universe, each a view over the same ticks, so conversion between them is exact. Calendars whose rules cannot be expressed (irregular, political, lost) are supported as **label-only calendars**: dates are stored as tick intervals with a free-text label. Relative-only dating ("before the Sundering") is expressed as ordering constraints checked by validation.
- **Limitation: one linear timeline of ticks per universe.** Time travel, realms where time runs at different speeds and cyclic time cannot be modelled as physics. They can be represented through alternate timelines, perspectives and per-region calendars. This is decision D18.

## 7. Canonical state management and alternate timelines

Four independent axes on every fact (entity, relationship, assertion, map feature):

1. **Canon status:** a data table. The built-ins are draft, proposed, canon, disputed, non-canon and superseded; the author can relabel them and add new ones. Each status declares whether it **counts as fact** for as-of views and validation (default: only canon). The brief's other two states are handled on other axes. **Alternate timeline** is axis 2, so a fact can be "canon within an alternate timeline". **Archived** is a lifecycle flag, so archiving never overwrites the status. Decisions D8 and D17.
2. **Timeline:** `canon` (main) or an alternate timeline with a parent and a divergence tick. Alternate timelines are **copy-on-write overlays**: they inherit parent facts that began before the divergence point, and add, override or tombstone records. **Entities keep one permanent identity across timelines**; only their per-timeline state is versioned, so references never break. Relationships and time-varying values carry a lineage id with one row per timeline version. Canon rows are never modified. All of this is verified by test, including nested timelines, tombstones, timeline-only entities and the reviewers' edge cases ([resolution rule](../architecture/data-model.md#identity-vs-version-alternate-timelines)).
3. **Perspective:** `NULL` = objective world fact; otherwise the in-world source (a chronicle, institution, character) that *claims* it. An imperial history and a foreign account can disagree without either being a canon contradiction. Objective queries exclude claims (verified by test for relationships and entities); perspective views include them, and disagreements with objective facts can be listed.
4. **Provenance:** `source_ref` (manual, import batch, scenario run/event, citation).

**Continuity validation** is a set of rules, built-in and user-defined (§11), run incrementally on save and fully on demand. Findings are persisted in `validation_issue` keyed by a stable fingerprint, so **acknowledgements and intentional overrides survive re-validation**. Severity follows the interval semantics: a contradiction under every reading of the dates is an **error** (definite structural problem); one that holds only under some readings is a **warning** (potential narrative inconsistency). Verified by test in the spike for lifespans: unknown and one-sided bounds, start and end, source and target participants, per timeline, with tombstones and non-fact statuses excluded. Validation never edits lore.

Built-in rule families planned for M3: chronology (end before start, effect before cause), lifespans vs participation, conflicting exclusive relationships (two sovereigns of one territory at once), missing prerequisites, dangling references, cyclic hierarchies, and user-defined physical/magical constraints.

## 8. Map rendering and geographical data

| Option | Verdict |
|---|---|
| **OpenLayers 10** (BSD-2, 10.11 current) | **Recommended.** Native support for non-geographic pixel projections and static or tiled images; built-in Draw/Modify/Snap/Select interactions (no plugins needed for editing); WebGL vector layers for large feature counts; mature and actively released. |
| Leaflet | Simple and popular (`CRS.Simple`), but the stable line is 1.9.4 (May 2023) while 2.0 has been in beta for over a year (2.0.0-beta.6, Dec 2026). Drawing needs third-party plugins. Transition risk. |
| MapLibre GL JS | Excellent for geographic vector tiles; Web-Mercator/geographic assumptions are a poor fit for invented worlds and image maps. |
| Custom Canvas/PixiJS/deck.gl | Full control, but re-implements hit-testing, editing, layers and tiling. |

Design:

- A **map** is a document with a base image (or none, for schematic maps) and a pixel coordinate space. Large images are **tiled locally** by the Rust core into an XYZ pyramid, which is offline and fast.
- **Map features** (point, line, polygon as GeoJSON in map coordinates) always reference an **entity id**: a marker *is* the city, a polygon *is* the province's extent. Features carry valid-time intervals and timeline ids like any fact, which enables **historical map states** (a time slider) and alternate borders.
- **Hierarchical navigation:** a feature may link to a child map (galaxy → system → planet → continent → province → settlement). Maps are documents linked by entity, so a universe with no planets never sees a planet map.
- **Layers** are user-defined (political, trade routes, religions...) and can be filtered by relationship/attribute queries.
- **Out of scope** unless later justified: procedural planet/terrain generation, 3D globes, GIS reprojection.

## 9. Rich-text and Markdown editing

**Storage: Markdown** (CommonMark + GFM tables/tasks) with one documented extension. Entity links use standard Markdown link syntax with a custom scheme: `[the first emperor](swu://entity/<uuid>)`. It renders as a normal link in any Markdown tool. Display text is free, and the target is an id, so renames never break links. On save, links are extracted into the `reference` table (backlinks). Markdown export rewrites them to relative file paths (Obsidian/any-viewer compatible).

| Editor | For | Against |
|---|---|---|
| **CodeMirror 6** (6.44, active; source moved from GitHub to the author's own forge in 2026) | Lossless Markdown; live-preview decorations (the Obsidian approach); excellent performance on long documents; autocomplete for entity links | Source-oriented; less familiar to writers who expect a word processor |
| TipTap 3 / ProseMirror (TipTap 3.35 active) | True WYSIWYG; collaborative-ready; comments/marks | Markdown round-trip is not lossless for all constructs; larger dependency tree |
| Lexical (0.54, pre-1.0) | Fast, modern | Pre-1.0 API churn |
| Milkdown (ProseMirror-based Markdown WYSIWYG) | Markdown-first WYSIWYG | Smaller project; same round-trip caveats |

**Recommendation:** CodeMirror 6 with live preview for the encyclopedia (M2). Re-evaluate a WYSIWYG editor for the Narrative Studio (M6) based on how you work; the storage format stays Markdown either way. Decision D5.

## 10. Modular simulation architecture

(Deferred to M7+; designed now only so the core does not preclude it.)

- **Separate crate** (`sws-sim`) that depends on the core's **read-only** canon interface and its own scenario store. It has no write path to canon (enforced by types: the simulation receives a `CanonSnapshot`, not a repository).
- **Deterministic fixed-step kernel.** Configurable step (day/month/year). Modules declare a cadence (e.g. demographics yearly, diplomacy monthly) and their read/write sets. They execute in a fixed, documented order, so the same inputs always give the same outputs.
- **Data-oriented state:** components in tables (population groups, stockpiles, relation matrices, agent memories) rather than objects. **Aggregate populations** (population groups whose dimensions, such as species, culture, location or class, are chosen by the author as data, not built in) model billions of inhabitants in thousands of rows; only **notable characters** are individual agents. Entities outside the scenario scope are fixed exogenous inputs (level-of-detail control).
- **Decision-making:** utility-based action selection with **recorded consideration scores**, which makes it explainable ("chose to negotiate: scarcity 0.8 × trust 0.6 × doctrine 1.2"). Behaviour policies are data (weights per culture/government/personality trait); rule-based fallbacks and goal hierarchies can be added per module.
- **Seeded randomness:** a counter-based RNG keyed by (scenario seed, module, tick, entity). Results do not depend on iteration order or threading, so runs are reproducible. Floating-point determinism is preserved by avoiding platform `libm` transcendental functions (use a pure-Rust `libm`) and by fixed iteration order.
- **Causal event log:** every consequential development records date, participants, prior conditions, trigger, applied rules, modifiers, decision scores, outcome, affected entities and parent events. Together these form a causal DAG that the UI can display and reports can narrate (§21 of the brief).
- **Incomplete data:** modules declare required inputs. Entities missing them are excluded or use **scenario-level assumptions** recorded in the scenario (never written to canon), so missing information is never silently invented.
- **Operations:** runs on a background thread with progress events, cancellation tokens and periodic checkpoints to the scenario store (crash-safe resume).

## 11. Configurable world rules

One rule framework serves three uses: **validation constraints** (M3), **calculated fields** (M2) and **simulation dynamics** (M7+).

- A **rule** is a data document: scope (entity types, regions, eras, timelines), a **condition**, and either a **constraint** (must hold → validation issue of a chosen severity) or **effects** (simulation: modify a value, emit an event, propose a relationship).
- **Expression language: CEL (Common Expression Language)** via `cel-rust` (MIT, 0.16, active). CEL is non-Turing-complete: evaluation always terminates and has no side effects or I/O. Its comprehension macros do iterate over collections, so expressions from imported packages still need cost and size limits. It is typed, readable (`entity.population > 1000000 && has(entity.capital)`) and proven in Kubernetes and Envoy. Because `cel-rust` is pre-1.0, it is wrapped behind our own `Expression` interface so it can be replaced.
- **Worldbuilder UX:** a form-based rule builder (pick type → field → comparison → value; combine with all/any) that generates CEL, plus a raw expression editor with validation for advanced users. Rules can be tested against sample entities before being enabled.
- **Alternatives considered:** JSON-Logic (verbose, untyped), Rhai/Lua as the primary language (Turing-complete, so it needs operation limits and is harder to analyse statically), and a custom DSL (maintenance burden).
- **Advanced scripting** (experimental, M11+): WebAssembly modules under `wasmtime` with fuel/memory limits and no host I/O. That is the strongest isolation for shared content packages. Rhai with operation limits is a lighter alternative. Not part of the first release.

## 12. Scenario isolation and promotion into canon

- A **scenario** lives in its own SQLite file (`scenarios/<id>.sqlite`) inside the universe folder. It holds its configuration (start date, timeline, participants, enabled modules, assumptions, seed), a **frozen snapshot** of the selected canon subset copied in at creation, the simulation state checkpoints, the causal event log, and the resulting **proposed changes**.
- The canon database is **never opened writable by the simulation** (separate file, read-only snapshot step).
- **Comparison:** multiple runs (different seeds or assumptions) of one scenario can be diffed side by side: entity state deltas, event lists, causal chains.
- **Promotion** is a canon-side operation. The author reviews proposed changes (accept/reject individually) → they are written in one transaction with canon status `proposed` (default) or a chosen status, provenance `scenario://<id>/run/<n>/event/<id>`, and revision entries. A whole run can alternatively be promoted **into a new alternate timeline** instead of main canon.
- Discarding a scenario deletes its file; canon is unaffected.

## 13. Performance and scalability

Targets (to be enforced by benchmarks from M1): 10k entities, 100k relationships, 50k+ time-varying values, 1k documents per universe; interactive queries < 50 ms; search < 100 ms; universe open < 2 s; no UI frame blocked by I/O.

- **Spike timings** at target scale (in-memory): ≤0.3 ms for point, timeline-resolved and search queries; 0.1–0.2 ms for a 2-hop neighbourhood with code-driven traversal; 15–18 ms for a whole-world alternate-timeline snapshot.
- **Found during the spike (observed during development; the committed code includes the fixes):**
  1. SQLite 3.35 chose a per-query *automatic* index after `ANALYZE` (0.2 ms became ~800 ms); covering indexes fixed it.
  2. Unindexed override lookups made overlay resolution take 30 s.
  3. SQLite 3.39 builds a Bloom filter over the whole table on every recursive traversal (11.8 ms and growing with table size), so traversal moved into code.
  4. Path-based cycle detection grew exponentially with depth.

  **Consequence:** query plans differ between SQLite versions. The storage layer's tests include query-plan assertions and benchmarks, run against the SQLite version production actually bundles.
- WAL mode; one writer thread plus a read connection pool in the core.
- **Event-driven UI:** the core emits change events (record ids) after each transaction; the UI invalidates only affected queries. No polling.
- Background jobs (import, full validation, map tiling, export, simulation) run off the UI thread with progress reporting and cancellation.
- Incremental validation: only changed records and their dependents are revalidated on save.
- Virtualised lists/tables in the UI; graph views are bounded by depth/filters by default.

## 14. Backup, restoration and data portability

- **Universe on disk** = a folder: `universe.sqlite`, `assets/` (content-addressed by SHA-256, deduplicated), `scenarios/`. It is self-contained and movable.
- **Archive** (`.swsarchive`, a ZIP): `manifest.json` (format version, app version, universe id, per-file SHA-256), a consistent database copy made with SQLite's online backup / `VACUUM INTO` (safe while the app runs), assets, optional scenarios, and optionally a human-readable export.
- **Restore** verifies checksums and format version, migrates forward **on a copy**, and restores to a **new** location. It never overwrites an existing universe without explicit choice.
- **Automatic rolling backups** (on close and daily, keep N, configurable location).
- **Open exports:** JSON (documented JSON Schema, lossless, re-importable), Markdown (one file per entity with YAML front matter, links rewritten to relative paths; Obsidian-compatible), CSV per entity type.
- **Imports** (Markdown folders/Obsidian vaults, CSV, JSON, images, maps) go through a staged **import session**: parse → validate → preview → duplicate detection (id match, then name/alias similarity) → explicit approval → single-transaction commit with provenance `import://<batch>`.

## 15. Packaging and distribution

- Tauri bundler: Windows **NSIS/MSI** (WebView2 is preinstalled on Windows 11; the installer should embed the offline WebView2 installer so setup does not require internet on older systems), macOS **.dmg**, Linux **AppImage/.deb/.rpm** (Flatpak later).
- **Code signing:** Windows (certificate or a cloud signing service, a recurring cost) and macOS (Apple Developer Program, $99/year, required for notarization; unsigned apps trigger Gatekeeper warnings). Unsigned builds work but show warnings. Decision D11.
- **Updates:** no automatic network access by default. An optional, opt-in update check using Tauri's signed updater, or manual downloads only. Decision D11.
- Portable mode (data next to the executable) is a low-cost addition.
- CI builds installers for all three OS from M1, so packaging problems surface early instead of in M12.

## 16. Development complexity and realistic milestone scope

See the [feasibility report](feasibility-report.md) for estimates and the [roadmap](../roadmap.md) for the revised milestones. Summary:

- A complete, independently useful worldbuilding application (M1–M6) is a **large but feasible** project: roughly 33–50 focused engineering weeks with AI-assisted development. It is not a weekend project.
- The simulation (M7–M9, with reporting in M10) is the highest-uncertainty part and roughly doubles total effort. The roadmap gates it behind a "Worldbuilding 1.0" release so it cannot delay the core.
- Main revisions to the provisional roadmap: temporal/canon fields and the rule expression engine come **early** (in the data model from M1, in validation by M3); packaging is set up in M1 instead of M12; the content-package format is defined when templates ship (M4) instead of M11.

## 17. Security, dependency and maintenance risks

- **Untrusted inputs:** imported archives (zip-slip path traversal, zip bombs: validate paths, cap sizes and ratios), Markdown/HTML (sanitise; strict Content Security Policy with no inline scripts and no remote origins), images (decode in Rust with dimension limits), content packages (rules are CEL: no I/O and guaranteed termination, plus cost/size limits on imported expressions; scripts are WASM-sandboxed if ever added).
- **Tauri capabilities:** minimal allow-list (no shell, filesystem scoped to universe folders and user-chosen import/export paths, no HTTP plugin by default).
- **No telemetry, no network** in normal operation.
- **Supply chain:** npm dependency trees are the largest exposure. Mitigations: keep the dependency count low, commit lockfiles, `cargo-deny` (licences + advisories) and `npm audit` in CI, Dependabot alerts, a short review note for each new dependency.
- **Ecosystem churn observed in M0:** Kuzu archived (2025); CodeMirror moved off GitHub (2026); Leaflet 2 in long beta; Tauri 3 in alpha. Mitigation: wrap third-party libraries behind thin internal interfaces where they touch core concepts (editor, map, expression engine).
- **Data at rest** is not encrypted (SQLite files). Optional encryption (SQLCipher) is a long-term aspiration, not planned.
- **Bus factor:** the project relies on AI-assisted development by one owner. Documentation, ADRs and tests are treated as deliverables, not overhead.

## 18. Testing and independent review procedures

- **Rust core:** unit and integration tests (`cargo test`); property-based tests (`proptest`) for interval logic, calendar conversion round-trips, timeline overlays and migrations; snapshot tests (`insta`) for exports and procedural reports; query-plan assertions; benchmarks (`criterion`) against generated universes at target scale.
- **Frontend:** Vitest component tests; end-to-end tests through `tauri-driver`/WebDriver on Windows and Linux (macOS has no WebDriver support for WKWebView, so macOS E2E is manual or limited).
- **Simulation (M7+):** determinism tests (same seed + inputs → identical state hash across runs and OS), scenario-isolation tests (canon file checksum unchanged after any simulation), causal-record completeness checks.
- **Representative test universes** (fixtures, generated in M1–M3): medieval fantasy kingdom with dynasties; hard-SF interstellar polity with star systems; contemporary/alternate-history setting; stateless nomadic culture; corporate state; a universe with no planets at all (a dream realm); a 13-month, 30-hour-day calendar with two eras; a deliberately incomplete and contradictory universe for validation tests.
- **Review procedure:** see [review process](../process/review-process.md). Codex is not available in this environment; independent subagents fill the Codex-1 (technical verification) and Codex-2 (architectural review/QA) roles. Every claim of testing states its evidence level: automated test, manual run in the application, or static inspection only.

## 19. Additional design notes (requirements not covered above)

- **Workspace UX:** dark and light themes; a keyboard-first command palette and configurable shortcuts; continuous autosave (every edit is a transaction, so there is no save button); **undo/redo** built on the revision log; breadcrumbs and tabbed documents; a contextual inspector; validation status in the status bar. No decorative game UI or mandatory full-screen views. Detailed in M1/M2 issues.
- **Accessibility and language:** keyboard reachability for every function, screen-reader labels, sufficient contrast in both themes, honouring reduced-motion settings. The UI is in English at first, with strings externalised from M1 so translation is possible later (decision D19). Universe *content* may be in any language and script (Unicode throughout, with user-supplied fonts for constructed scripts).
- **Measurement units:** unit kinds and units are universe data with conversion factors to a base unit. Measurement fields store a value and a unit key. Measurement fields ship in M2.
- **Universe templates, duplication, archival:** a template is a universe without content (types, relationship types, calendars, naming profiles, rules) that new universes copy. Duplication assigns a new universe id. Archived universes are hidden from the selector without deleting data (M1).
- **Content packages:** keys are namespaced by package, and collisions are resolved explicitly at import (map, rename or skip). Package format v1 arrives with templates in M4.
- **Language tools (M4):** IPA-aware phoneme input; user-supplied fonts for constructed writing systems; a weighted, seeded name generator driven by phonotactic patterns and per-category naming conventions defined as data. Building a general linguistic engine (full morphology parsing, sound-change simulation) is aspirational, not planned. Simple ordered sound-change rules for historical development are a candidate experimental feature.
- **Narrative Studio document model:** documents with an ordered tree of parts, chapters, scenes and sections; Markdown bodies; entity mentions recorded as references; an optional in-world date and perspective (so an in-world chronicle is itself a perspective source); named draft snapshots and revision history ([data model](../architecture/data-model.md)).
