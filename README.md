# Systemic Worldbuilding Studio

A professional, offline-first worldbuilding application with interconnected knowledge, complete authorial control, and optional emergent systemic simulation.

> **Status: Milestone M0 (research, architecture, feasibility).** There is no application code yet. The documents below are proposals awaiting owner approval.

## Principles

Fully functional without generative AI or any online service · local-first data you own · no mandatory simulation or time advancement · nothing changes canon without your approval · no built-in fictional setting, technology path or political model · extensible through data, not code.

## M0 documents

| Document | Purpose |
|---|---|
| [Architectural proposal](docs/m0/architecture-proposal.md) | The 18 investigation topics: alternatives, trade-offs, recommendations |
| [Decisions for approval](docs/m0/decisions-for-approval.md) | What the owner needs to approve before M1 |
| [Feasibility report](docs/m0/feasibility-report.md) | Verdict, evidence, risks, effort |
| [Data model](docs/architecture/data-model.md) | Provisional schema and its rationale |
| [Components](docs/architecture/components.md) | Component diagram and boundaries |
| [Roadmap](docs/roadmap.md) | Revised milestones with acceptance criteria |
| [ADRs](docs/adr/README.md) | Architecture decision records |
| [Review process](docs/process/review-process.md) | PR workflow, review roles, evidence levels |
| [Data-model spike](spikes/m0-data-model/README.md) | Executable feasibility evidence |
| [Review log](docs/m0/review-log.md) | Independent review findings and how each was handled |
| [Verification log](docs/m0/verification-log.md) | Commands and results behind version/status claims |

Also: [CONTRIBUTING.md](CONTRIBUTING.md) · [CHANGELOG.md](CHANGELOG.md) · [KNOWN_ISSUES.md](KNOWN_ISSUES.md)

## Running the M0 checks

```
python -m unittest discover -s spikes/m0-data-model -v
python tools/check_links.py
```
