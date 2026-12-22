# Speed measurements (#17)

**Goal:** know how fast the core is with a large universe, and notice when a change makes it slower.

- **Generator** (`crates/sws-core/tests/common/generator.rs`): the same universe every time for the same size, apart from the times in its history. By default 10,000 entries with articles of 500 words, 100,000 relationships and 50,000 assertions, ten relationships and five assertions per entry at any other size. One entry has a hundredth of all relationships, as a capital would. The app never runs `ANALYZE`, so the generator doesn't either: SQLite answers some questions differently after it. An alternate timeline changes or removes some of each. The words are a made-up vocabulary, a few common and most of them rare, as in real texts.
- **Measurements** (`crates/sws-core/benches/scale.rs`): opening, an entry's page, searches, as-of queries, neighbourhoods and the export. Each runs several times; the median counts. Through the core's own functions, except as-of queries and neighbourhoods: their services come in M2 and M3, so the benchmark asks the database with the core's rule for what a timeline shows.
- **Limits:** they find regressions and are not the targets of the M0 proposal. Where the core is far faster than its target, the limit is far below it, or a query that got fifty times slower would still pass. For search the limit is above the target of 100 ms, because the slowest one already takes 70 to 105 ms and CI machines are slower. All leave room for noise, so a small slowdown isn't noticed: the recorded results show those. See `docs/process/performance.md`.
- **CI:** a job on Windows and Linux runs it, shows the table on the run's page, keeps it as a file, and fails when a limit is passed.

## Alternatives

- Criterion: good statistics about microseconds, a large dependency, and no fixed limits.
- Comparing with the last run on `main`: CI machines differ from run to run by more than most regressions.

## Not included

The interface (drawing, scrolling), memory use, and benchmarks of saving.
