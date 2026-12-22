# Component Architecture

**Status:** Proposed (M0). Depends on [ADR-0002](../adr/0002-application-architecture.md) being approved.

## Component diagram

```mermaid
flowchart TB
    subgraph UI["Web UI (TypeScript / React), inside Tauri WebView"]
        direction LR
        Shell["App shell<br/>universe selector · global search · sidebar<br/>tabs · inspector · validation status"]
        Studio["Worldbuilding Studio<br/>encyclopedia · entity editors · graph<br/>timeline · maps · language tools"]
        Narrative["Narrative Studio<br/>manuscripts · context panel<br/>continuity hints"]
        Lab["Simulation Laboratory (M7+)<br/>scenarios · runs · comparison<br/>causal graph · promotion review"]
    end

    IPC["Typed IPC boundary<br/>Tauri commands (request/response) + events (change notifications, job progress)<br/>TypeScript types generated from Rust"]

    subgraph Core["Rust core library (no UI dependency)"]
        direction TB
        subgraph Services["Application services"]
            direction LR
            Universe["Universe<br/>create/open/archive/templates"]
            Schema["Schema &amp; migration"]
            Entities["Entities &amp; relationships"]
            Temporal["Temporal query<br/>as-of · timelines · calendars"]
            Canon["Canon &amp; validation"]
            Search["Search &amp; link index"]
            Revisions["Revision history"]
            Assets["Assets &amp; map tiling"]
            Portability["Import · export · backup/restore"]
            Naming["Language &amp; naming"]
            Docs["Documents"]
            Jobs["Background jobs<br/>progress · cancellation"]
        end
        Rules["Rules engine<br/>(CEL behind Expression interface)"]
        Store["Storage layer<br/>rusqlite · migrations · repositories · query-plan tests"]
    end

    subgraph Sim["Simulation crate (M7+), optional"]
        direction LR
        Kernel["Deterministic kernel<br/>fixed step · module schedule · seeded RNG"]
        Modules["Modules<br/>demography · economy · diplomacy · …"]
        Causal["Causal event log"]
        Report["Procedural reporting (M10)"]
    end

    CLI["sws CLI<br/>validate · export · backup · restore · migrate"]

    subgraph Disk["Universe folder"]
        DB[("universe.sqlite")]
        AssetFiles[("assets/")]
        EntryCopy["Entries/<br/>(copy for reading)"]
        ScenarioDB[("scenarios/*.sqlite")]
    end

    Shell & Studio & Narrative & Lab --> IPC
    IPC --> Services
    CLI --> Services
    Services --> Rules
    Services --> Store
    Store --> DB
    Assets --> AssetFiles
    Services -- "writes only" --> EntryCopy
    Lab -.-> IPC
    Services -- "read-only CanonSnapshot" --> Kernel
    Kernel --> Modules
    Modules --> Rules
    Modules --> Causal
    Causal --> Report
    Kernel --> ScenarioDB
    Canon -- "promotion (explicit, reviewed)" --> Store
    ScenarioDB -. "proposed changes" .-> Canon
```

## Boundaries and rules

| Boundary | Rule |
|---|---|
| UI ↔ core | All data access goes through typed commands; the UI holds no business rules and never touches SQLite. Change events carry record ids; the UI re-queries. |
| Services ↔ storage | Services own transactions and invariants (validation, reference extraction, revisions). Repositories are the only code that writes SQL. |
| Core ↔ simulation | Simulation receives a read-only `CanonSnapshot` and writes only to its scenario database. The only path back into canon is the promotion service, after review. |
| Rules | One expression engine for calculated fields, validation constraints and simulation conditions. Expressions cannot do I/O and always terminate. |
| CLI | Same services as the UI. Lets backup/restore/validate/export be tested and scripted headless, and keeps data recoverable without the UI. |

## Proposed code layout (M1)

Start small and split crates only when a boundary has proven itself (avoid premature structure):

```
crates/
  sws-core/        model types, storage, services, rules (modules, not crates, at first)
  sws-cli/         headless commands over sws-core
app/
  src-tauri/       thin command/event layer over sws-core
  ui/              React + TypeScript (Vite)
spikes/            throwaway feasibility code (not shipped)
docs/
```

`sws-sim` and `sws-report` are added in M7/M10 as separate crates. They are separate so the worldbuilding application builds and ships without them.

## Workspace UX skeleton (assessment, for M1/M2 design; names are placeholders)

```
┌───────────────────────────────────────────────────────────────────────────┐
│ [Universe ▾]  [ Search everything…                   ]   ⚠ 3  ◐ theme     │
├──────────────┬───────────────────────────────────────────┬────────────────┤
│ Studio       │ [Vael ×] [Ilse ×] [Timeline ×]            │ Inspector      │
│  Encyclopedia│ Polities › Vael                           │ Type: Polity   │
│  Graph       │ ┌─ Overview ─┬─ Attributes ─┬─ History ─┐ │ Status: Canon  │
│  Timeline    │ │ Markdown body with [links]              │ Timeline: Main │
│  Maps        │ │ …                                       │ Backlinks (12) │
│  Languages   │ │                                         │ Relationships  │
│ Narrative    │ └─────────────────────────────────────────┘ │ Issues (1)    │
│ Laboratory   │                                           │                │
├──────────────┴───────────────────────────────────────────┴────────────────┤
│ Saved · 0 errors · 3 warnings · As of: present (Canon)                    │
└───────────────────────────────────────────────────────────────────────────┘
```
