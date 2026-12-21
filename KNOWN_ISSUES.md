# Known Issues Register

Open limitations of the project in its current state. Each entry: id, description, impact, workaround/plan, status.

| ID | Issue | Impact | Plan | Status |
|---|---|---|---|---|
| KI-001 | Codex CLI not available in the development environment | Codex-1/Codex-2 review roles are filled by Claude subagents, which share the author's model (weaker independence) | Use Codex when the owner installs it; see [review process](docs/process/review-process.md) | Open |
| KI-002 | Web search failed during M0 research | Library comparisons rely on registry/API status checks (2026-12-21) plus prior knowledge, not current reviews or benchmarks | Re-verify each library when first adopted (spike per dependency) | Open |
| KI-003 | No application exists yet | Nothing UI-related, packaging-related or simulation-related has been run. All of it is assessment | M1 walking skeleton | Open |
| KI-004 | Spike timings are from an in-memory database on one Windows machine (SQLite 3.35.5) | File-backed/WAL performance and other OS not measured | M1 benchmarks on file databases in CI on three OS | Open |
| KI-005 | No licence chosen | Repository is private; the project cannot accept outside contributions or be distributed | Owner decision D10 | Open |
| KI-006 | The spike is Python; production core is proposed in Rust | Spike code is not reusable | Intentional: stack-neutral evidence; delete/archive after M1 | Accepted |
