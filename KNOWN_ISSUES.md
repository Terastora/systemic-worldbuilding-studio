# Known Issues Register

Open limitations of the project in its current state. Each entry: id, description, impact, workaround/plan, status.

| ID | Issue | Impact | Plan | Status |
|---|---|---|---|---|
| KI-001 | Codex CLI not available in the development environment | Codex-1/Codex-2 review roles are filled by Claude subagents, which share the author's model (weaker independence) | Use Codex when the owner installs it; see [review process](docs/process/review-process.md) | Open |
| KI-002 | Web search failed during M0 research | Library comparisons rely on registry/API status checks (2026-12-21) plus prior knowledge, not current reviews or benchmarks | Re-verify each library when first adopted (spike per dependency) | Open |
| KI-003 | No application exists yet | Nothing UI-related, packaging-related or simulation-related has been run. All of it is assessment | M1 walking skeleton | Open |
| KI-004 | Spike timings are from an in-memory database on one Windows machine (SQLite 3.35.5) | File-backed/WAL performance and other OS not measured | M1 benchmarks on file databases in CI on three OS | Open |
| KI-005 | No licence (owner decision: private, all rights reserved) | No outside contributions or distribution | Revisit only if the owner decides to open-source | Accepted |
| KI-007 | Spike timings differ between SQLite versions (recursive traversal 0.3 ms on 3.35 vs 11.8 ms on 3.39); production would bundle a newer SQLite (3.55) that was not measured | Performance claims are version-specific | M1 benchmarks against the bundled SQLite; traversal implemented in code | Open |
| KI-008 | Spike revision/update triggers for relationships and assertions are not written (insert/delete only) | Spike does not demonstrate update history for those tables | Production generates all triggers per table; M1 tests | Accepted |
| KI-009 | Recalled facts not re-verified in M0: Apple Developer Program price, Windows signing costs, WebView2 preinstallation on Windows 11, Library of Congress format listing | Decision D11 inputs may be out of date | Re-check before D11 is decided | Open |
| KI-010 | "Ends with participant" (end anchors) is designed but not implemented: in the spike, as-of queries treat a blank end as unbounded; validation skips blank ends on must-exist types | A dead ruler with a blank reign end would show as ruling after death in as-of views | M3 (data-model.md, "End anchors") | Open |
| KI-011 | Full-text index holds every timeline version, including tombstones | Search must filter by timeline | M1 search issue | Open |
| KI-012 | Folder is typed as a path; there is no folder picker yet | Awkward for long paths | Workspace basics issue (M1) | Open |
| KI-013 | Offline run with networking disabled not done (owner declined to switch networking off) | Issue #5's offline criterion is supported by a network capture, not proven by a run | Revisit when convenient | Open |
| KI-015 | The WebView2 runtime opens one HTTPS connection to Microsoft even with background-networking flags; our code opens none | Not "zero network" at the OS level; the app does not depend on it | Investigate WebView2 policies (e.g. group policy, a fixed-version runtime) in a later milestone | Open |
| KI-014 | Installer build on Windows fails if the checkout and %TEMP% are on different drives (a Tauri bundler move) | Local builds only; CI unaffected | Workaround in README | Open |
| KI-016 | Schema v2 review minors (#6): a write-protected universe gets a backup and then a generic write error; two processes opening the same old universe both back up (the second fails safely); timeline chains deeper than 64 levels are cut off silently; primary-key changes log under the new key | Edge cases; no data loss found | Workspace/entity services issues (M1) | Open |
| KI-017 | Universe management review minors (#7): peek may create SQLite `-shm`/`-wal` side files; ATTACH/VACUUM INTO take paths via lossy UTF-8; the recent list compares paths as text, has no size limit and is not safe for two app instances writing at once; very long names fail with a raw OS error on duplicate; "X (copy)" duplicates to "X (copy) (copy)"; the event listener re-subscribes when "Show archived" changes; asset isolation of duplicates is not tested | Edge cases; no data loss found | Workspace basics (#14) / later hardening | Open |
| KI-006 | The spike is Python; production core is proposed in Rust | Spike code is not reusable | Intentional: stack-neutral evidence; delete/archive after M1 | Accepted |
