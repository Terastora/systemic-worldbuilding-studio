# M0 Verification Log

Commands and results behind the "verified status" claims in the M0 documents. Run on 2026-12-21 from the development machine. Web search was unavailable, so registry and GitHub APIs were used instead.

## Tooling

| Check | Command | Result |
|---|---|---|
| Codex CLI | `codex --version` | `codex: command not found` |
| GitHub CLI | `gh auth status` | Logged in |
| Python / SQLite | `python -c "import sqlite3; print(sqlite3.sqlite_version)"` | Python 3.9.5 / SQLite 3.35.5; Python 3.10.10 / SQLite 3.39.4 (via `py -3.10`) |
| GitHub Actions tags | `gh api repos/actions/checkout/releases/latest`, same for `setup-python` | checkout v7.0.1, setup-python v7.1.0 |

## Library status

Command pattern: `gh api repos/<owner>/<repo>` (archived flag, last push, licence) and `.../releases/latest`; `https://registry.npmjs.org/<package>` dist-tags; `https://crates.io/api/v1/crates/tauri`.

| Project | Archived | Latest release (date) | Licence |
|---|---|---|---|
| tauri (crate) | no | stable 2.13.1; 3.0.0-alpha.7 (2026-12-13) | Apache-2.0 (GitHub) |
| @tauri-apps/api (npm) | — | 2.13.0 latest; 3.0.0-alpha.4 next | — |
| electron | no | v45.8.2 (2026-12-18) | MIT |
| kuzudb/kuzu | **yes** | v0.11.3 (2025-10-10) | MIT |
| cel-rust | no | v0.16.1 (2026-11-24) | MIT |
| Leaflet | no | stable 1.9.4 (2023-05-18); 2.0.0-beta.6 (2026-12-03) | BSD-2-Clause |
| OpenLayers (`ol`) | no | 10.11.0 (2026-10-04) | BSD-2-Clause |
| maplibre-gl-js | no | v6.23.0 (2026-12-18) | BSD-3-Clause (GitHub reports NOASSERTION) |
| CodeMirror (`@codemirror/view`) | GitHub mirror archived 2026-04; package active | 6.44.3 (2026-12-10); repository now `code.haverbeke.berlin` | MIT (GitHub reports NOASSERTION) |
| ProseMirror (`prosemirror-model`) | — | 1.25.13 (2026-11-08); repository now `code.haverbeke.berlin` | MIT (not checked) |
| TipTap | no | v3.35.3 (2026-12-18) | MIT |
| Lexical | no | v0.54.0 (2026-12-02) | MIT |
| Milkdown | no | v7.26.1 (2026-12-20) | MIT |
| Cytoscape.js | no | v3.35.1 (2026-12-09) | MIT |
| Sigma.js | no | 4.1.2 (2026-12-17) | MIT |
| Rhai | no | v1.27.0 (2026-10-21) | Apache-2.0 (GitHub) |
| mlua | no | v0.12.3 (2026-11-22) | MIT (GitHub reports NOASSERTION) |
| wasmtime | no | v52.0.0 (2026-12-21) | Apache-2.0 |
| rusqlite | no | v0.44.0 (2026-12-10) | MIT |
| SQLite | — | tag version-3.55.0 | Public domain |
| DuckDB | no | v2.0.1 (2026-11-20) | MIT |
| Automerge | no | js 3.6.0 (2026-12-18) | MIT |
| Dolt | no | v2.8.6 (2026-12-19) | Apache-2.0 |
| React | no | v19.3.1 (2026-10-14) | MIT |
| Svelte | no | 5.63.0 (2026-12-20) | MIT |

Licences marked "GitHub reports NOASSERTION" were taken from prior knowledge of the project's licence file and should be confirmed when the dependency is adopted.

## Spike runs

| Run | Result |
|---|---|
| `python -m unittest discover -s spikes/m0-data-model` (Py 3.9.5, SQLite 3.35.5) | 15 tests OK |
| `py -3.10 -m unittest discover -s spikes/m0-data-model` (Py 3.10.10, SQLite 3.39.4) | 15 tests OK |
| `python tools/check_links.py` | All relative links resolve |

Timings: see [the spike README](../../spikes/m0-data-model/README.md#timings-2026-12-21-windows-11-in-memory-database).
