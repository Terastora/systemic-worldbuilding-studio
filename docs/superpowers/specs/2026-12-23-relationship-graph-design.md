# Chart of ties: the relationship graph (#22)

**Status:** approved by the owner on 2026-12-23 with every recommendation. All three parts are built. Drawings: `2026-12-23-relationship-graph-screens.html`.

## Built differently from the proposal
- **Unsure** is a tie that is claimed, or whose status isn't fact, except a draft with a draft at either end. New entries start as drafts, so with the plain rule every tie of a new world would be marked. Once both entries are more than drafts, a tie that is still one is marked; the key says so. A status that isn't fact is always named, marked or not.
- `GraphNode` also has `type_name`, `from` and `to`; `GraphEdge` also has `unsure`, `fact`, and `claimed_by` holds the name. `Graph` has `cut` (entries left out), `cut_ties` (lines left out) and `hidden` (the centre's ties to archived entries while those are off). `more` counts only ties that the ticks let through.
- Types have a mark of their own (circle, square, and so on), explained in the key.
- The sidebar's "Graph, later" is now **Chart of ties**: it opens the ties of the entry that is open.
- Making another entry the centre reuses the chart's tab; Back returns. Depth, ticks and Chart or List stay as they are until the universe is closed.
- A tie's own actions are reached by a right-click on its line, and from its sentence in the list and on the card.
- After a click the entry is marked at once; the chart makes room, and the card takes presses, only after the time of a double click.
- Removing a relationship is left to the entry's page, where it can be undone.
- Two saved views can't have the same name. The button above the chart says which view is in use, and "changed" once something else is shown. In the sidebar the views are listed once there is one; choosing one opens the chart of the entry that is open.
- A view whose `body` can't be read is listed as one that can't be read, can only be deleted (without Undo), and is named by `validate`; an import with one is refused, as is one with a name the app wouldn't take (blank, over 100 characters, control characters, in use). A `body` without `kinds` counts as unreadable, so that it never means "all".

## Goal
From any entry, see who and what is tied to it, directly and through others, and be able to say *how*.

## What exists
- `relationship` rows, indexed on both ends; `resolved(Fact::Relationship, …)` (`resolve.rs:27`) gives the selected timeline's edges and drops those with an entry that isn't there.
- `relationships(timeline, entry)` reads one entry's lines in words; it also works out problems, more than a graph needs. They are shown, and edited, on the entry's page.
- `benches/scale.rs` already walks 1 and 2 steps (limits 3 ms, 20 ms; 30 ms from an entry with a thousand links), but in the benchmark only, not in the core.
- ADR-0005: traversal in code, breadth first; names Cytoscape.js for drawing. `saved_query` is planned for graph presets (`data-model.md`). CSP allows inline style; no drawing library is installed (bundle: 1.25 MB of JS). The schema is at version 7 and exports at format 3.

## Approaches for drawing
| | For | Against |
|---|---|---|
| **A. Own "range ring" layout on canvas (recommended)** | Ring = number of steps, so distance can be read off. Same picture every time. Looks like the app's maps. No dependency; about 300 lines | We write pan, zoom, hit testing and label hiding. No dragging or free arrangement |
| B. Cytoscape.js (ADR-0005) | MIT. Pan, zoom, selection, several layouts ready | About 110 KB compressed, 400 KB raw (from memory, check). Its force layouts move things around between runs or need pinning; restyling to a chart still takes work; no accessible view either |
| C. d3-force + own canvas | ISC, small | Physics layout: distance means nothing, and one added link reshuffles the chart |

A was chosen, with a short amendment to ADR-0005. Canvas rather than SVG: 500 nodes and up to 2000 lines pan by redrawing one surface; hit testing is a loop over 500 points.

## Core and commands (new `relationships/graph.rs`; a Tauri command of the same name each)
```rust
pub struct GraphQuery { pub centre: String, pub depth: u8 /* 1..=4 */, pub kinds: Option<Vec<String>> /* None: all */,
                        pub archived: bool, pub unsure: bool /* disputed, draft, claims */ }
pub struct GraphNode { id, name, type_id, step: u8, via: Option<String> /* edge to the node that found it */,
                       archived: bool, canon_status: String, more: u32 /* ties not drawn */ }
pub struct GraphEdge { id, kind, source, target, phrase, inverse_phrase, from, to /* as typed */,
                       canon_status, claimed_by: Option<String> }
pub struct Graph { nodes: Vec<GraphNode>, edges: Vec<GraphEdge>, cut: bool }

pub fn neighbourhood(&self, timeline: &str, query: &GraphQuery) -> Result<Graph>
pub fn graph_presets(&self) -> Result<Vec<GraphPreset>>
pub fn save_graph_preset(&self, preset: &GraphPreset) -> Result<GraphPreset>   // empty id: new
pub fn delete_graph_preset(&self, id: &str) -> Result<()>
```
- Breadth first, two prepared indexed lookups per node (`x.source_id = :id`, `x.target_id = :id`), no recursive SQL over relationships. (`resolved` keeps its small recursive walk of the *timeline chain*.)
- Names and types are read once per step with `BY_IDS`. The outermost ring is looked up too, for lines among drawn nodes and for `more`.
- Filters apply while walking: an unticked kind is not followed, a hidden entry is not passed through. The centre always shows.
- `depth` out of range is refused; an unknown kind id matches nothing.

## An entry with thousands of links
- At most **500 nodes** and **2000 lines**; the centre adds at most 200 neighbours, every other node at most 40. Nearer steps come first.
- Within a node, neighbours are taken in order of kind name, entry name, id, so the same data is cut the same way.
- What is left out is said: `+1 240` beside the node, and a line "Showing 500 of more. Untick a kind or lower the depth." The list view of that node's page still has all of them.
- shortcut: a hub's rows are all read before cutting. Fine at a thousand (50 ms limit today); add a `LIMIT` if 10 000 turns out slow.

## Layout, the same every time
Computed in `app/ui` (`graphLayout.ts`, a pure function of `Graph`, no random numbers, no clock):
1. The centre in the middle. Each node hangs under the node that found it (`via`); children sorted as above.
2. Each subtree gets a slice of the circle in proportion to its leaves, starting north, clockwise.
3. Ring *k* is as wide as its node count needs; a crowded ring becomes two to four staggered bands.
4. Other lines are drawn as bent routes. Nothing is simulated or animated into place.

## On screen
- A tab of its own, "Ties of Edda", reached from the relationships heading, any entry's right-click menu and the command list.
- **Depth** 1–4, a **key** that doubles as the kind filter (line pattern per kind, never colour alone), "Also show: unsure, archived".
- Click selects: a card says how it is tied to the centre, step by step, with dates. Double click or Enter moves the centre there (tab history goes back).
- Names always for the centre, step 1 and the selection; the rest appear when zoomed in enough not to overlap.
- Right-click on a node: open, edit, history, make centre, hide ties of this kind, show only these, add relationship, archive/restore, picture, then the chart's own (fit, zoom, chart/list, save view, back). Right-click on a line and on empty map get their own full lists. Items only where they work (the existing `PageMenu`).

## Keyboard and screen reader
- **Chart | List** switch. The list holds the same `Graph`: headings per step, each line "Aldric II, person: parent of Edda, via Edda", with the same actions. It is the screen-reader view; the canvas is named and points to it.
- The chart is one tab stop: left/right moves along a ring, down/up moves in/out (`via`), Enter centres, the menu key or Shift+F10 opens the menu, +/−/0 zoom and fit. The selection is announced in a polite live region.

## Archived, disputed, removed, dates
- **Archived:** hidden by default (question 2); shown hollow and faded.
- **Disputed, draft, claims** (status that doesn't count as fact, or a perspective): shown, broken line with "?", off with one tick.
- **Removed in this timeline:** not an edge here, so not drawn; the entry page keeps "Bring back".
- **Dates:** shown as typed, on the card, in the list and on the selected line. The chart does not filter by date (question 3).
- Switching timeline reloads the same centre; an entry that isn't there says so.

## Presets
A preset is *filters, not a place*: name, depth, kinds, archived, unsure. So "Bloodlines" or "Technology neighbourhood" works from any entry.
- Migration 0009 (0008 is taken by other work): `saved_query(id, kind, name, body JSON)`; the app checks the kind (`graph`), since SQLite would need the table rebuilt to widen a CHECK for the kinds planned later, with revision triggers as `picture` has.
- Export format 5 (4 is taken by the same work): list `saved_queries` and the schema; `body` joins the JSON columns; files of older formats read with none. Exports are what prove nothing is lost.
- Backups and duplicating copy the database, so presets come along; "new from template" copies them (they are structure).
- A deleted kind stays as an unknown id and matches nothing: `Some([])` must never turn into "all". The menu says "1 kind no longer exists".

## Tests for each criterion
| Criterion | Automated | By hand |
|---|---|---|
| Breadth first over resolved edges | steps and `via` against a simple in-memory walk on random graphs; branch add/remove/born-after; circle; self-link; query plans use both end indexes, no scan | alternate-history world |
| Ego graph, depth, kind filters | depth 0/5 refused; filtered kind not passed through; archived/unsure; caps and `more`; same result twice | medieval: Edda, depth 1 to 3 |
| Presets as data | save, rename, delete; export/import round trip incl. older formats; deleted kind; template copy | save "Bloodlines", reopen |
| 500 nodes interactive | bench: 500 nodes from a hub, limit 200 ms; layout under 50 ms and identical twice; no two nodes overlap | seeded 500-node universe on Windows and Linux: open, pan, zoom, select; record times and machine in `docs/` |
| Keyboard and reader | names, keys, list matches the graph (as `access.test.tsx`) | Narrator on Windows |

## Pull requests
1. **Core:** `graph.rs`, command, plan guard, benchmark.
2. **Chart and list:** layout, canvas, tab, filters, card, menus, keyboard.
3. **Saved views and proof:** migration, export 5, preset UI, 500-node manual run documented. Closes #22.

## Left out
Dragging nodes, saved positions, path finding between two chosen entries, filtering by entry type, view at a date, family-tree layout, picture export of the chart, very large overviews (whole universe), ties from fields and article links (only relationships are drawn).

## Questions for the owner (all answered as recommended)
1. **Should the chart open as its own tab, or sit inside the entry's page?** Recommended: its own tab. A chart needs the room, and you can keep it open next to the article.
2. **Should archived entries be left off the chart until you ask for them?** Recommended: yes. Archiving means "out of my way"; one tick brings them back.
3. **Do you need "show me the ties as they were in year 1077" now?** Recommended: not yet. Dates are shown; a year slider can follow once calendars exist.
