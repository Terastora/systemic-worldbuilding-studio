# ADR-0002: Tauri 2 shell, Rust core, TypeScript/React UI

**Status:** Proposed. Pending owner approval (M0)  
**Date:** 2026-12-21

## Context
The application needs a desktop experience, offline operation, rich text editing, interactive graphs and maps, complex relational/temporal data, CPU-heavy optional simulation, and long-term maintainability. See [proposal §1–2](../m0/architecture-proposal.md#1-application-architecture).

## Decision
- **Shell:** Tauri 2 (stable line; currently 2.13). Do not adopt Tauri 3 while it is alpha.
- **Core:** a Rust library containing the domain model, storage, services, rules and import/export, with no UI dependency, plus a CLI over the same services.
- **UI:** TypeScript + React 19 + Vite in the system WebView, talking to the core only through typed Tauri commands and events (TypeScript types generated from Rust).

## Alternatives considered
- **Electron + TypeScript:** single language and consistent Chromium rendering, but ~100+ MB footprint, a weaker fit for simulation, and a larger security surface. It remains the fallback if WebView differences (especially Linux WebKitGTK) block maps/graphs. That switch is possible because the core is UI-independent.
- **Local web server + browser:** not a real desktop app; fragile autosave lifecycle.
- **Native GUI toolkits:** rich text, graphs and maps would have to be built from scratch.
- **Svelte instead of React:** lighter, but a thinner ecosystem for docking layouts, data grids and editor integrations.

## Consequences
Two languages. The UI must be tested on three WebViews from M1. Headless testing of all data logic through the core and CLI. Small installers.
