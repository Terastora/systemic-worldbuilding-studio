# ADR-0002: Tauri 2 shell, Rust core, TypeScript/React UI

**Status:** Accepted (owner approval 2026-12-21, issue #4)  
**Date:** 2026-12-21

## Context
The application needs a desktop experience, offline operation, rich text editing, interactive graphs and maps, complex relational/temporal data, CPU-heavy optional simulation, and long-term maintainability. See [proposal §1–2](../m0/architecture-proposal.md#1-application-architecture).

## Decision
- **Shell:** Tauri 2 (stable line; currently 2.13). Do not adopt Tauri 3 while it is alpha.
- **Core:** a Rust library containing the domain model, storage, services, rules and import/export, with no UI dependency, plus a CLI over the same services.
- **UI:** TypeScript + React 19 + Vite in the system WebView, talking to the core only through typed Tauri commands and events (TypeScript types generated from Rust).

## Alternatives considered
- **Electron + the same Rust core (native Node module, e.g. napi-rs):** keeps the Rust core and gains consistent Chromium rendering, at the cost of ~100+ MB footprint, Chromium update cadence and per-platform native-module builds. **This is the planned fallback** if WebView differences (especially Linux WebKitGTK) block maps or graphs. Only the shell layer would change.
- **Electron + TypeScript everywhere:** single language, but gives up the Rust core (simulation performance, memory safety, headless CLI in the same language as the app) and has a larger security surface.
- **Local web server + browser:** not a real desktop app; fragile autosave lifecycle.
- **Native GUI toolkits:** rich text, graphs and maps would have to be built from scratch.
- **Svelte instead of React:** lighter, but a thinner ecosystem for docking layouts, data grids and editor integrations.

## Consequences
Two languages. The UI must be tested on three WebViews from M1. Headless testing of all data logic through the core and CLI. Small installers.
