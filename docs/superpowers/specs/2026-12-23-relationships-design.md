# Relationships: kinds, editor, dates and rules (#21)

**Status:** approved as drawn by the owner on 2026-12-23, with the three recommendations under "Questions for the owner". Screens: [2026-12-23-relationships-screens.html](2026-12-23-relationships-screens.html) (open it in a browser). Line numbers are those of commit `ac4051d`.

## Goal
The author says how entries belong together ("Edda ruled Orrenmark, year 1077 to year 1101 day 3"), in words of their own choosing. Each relationship is written once and reads naturally on both pages. Kinds of relationship are data, so any genre fits (ADR-0005).

## What exists
- **Tables:** `relationship_type` with both labels, `directed`, `acyclic`, must-exist for each side, allowed types and a metadata schema (`migrations/0002_core_schema.sql:313`). `relationship` with one row per timeline, four date bounds, `dates_meta`, strength, canon status, perspective, `source_ref`, metadata and tombstone (`:365`). Indexes on both ends (`:571`).
- **Timelines:** `resolve.rs:27` shows a relationship only if both entries are in the timeline. Tested in `resolve/tests.rs:312, 331`.
- **Log:** triggers record every change, updates included (`0002:387-430`). The history (`history.rs:89`) doesn't read these rows.
- **Deletion:** an entry with relationships can't be deleted for good, and the other entry is named (`entries.rs:136-143`). One from an entry to itself goes with it (`:552`).
- **Copies:** export and import (`export.rs:32, 38`), a new universe from a template (`universe.rs:319`) and duplicating a universe (`:237`) carry them. There is no "duplicate entry" in the app.
- **Field definitions** and their checks for entry types (`types.rs:41, 521-567`) can serve a kind's own fields.
- **Test worlds:** all seven have relationships: undated parents, a disputed marriage with an uncertain end, a claimed reign (medieval); shares as strength (corporate); lanes without a direction (interstellar); the same pasture every year (nomadic); one to itself (dream); one removed in a branch (alternate history); a circle of parents and two rulers at once (contradictory).

## What is missing
- Any service, command or screen: `resolved(Fact::Relationship…)` is used only by tests and the benchmark, and nothing enforces a rule.
- Columns the issue asks for: **status** and **notes**. (`source` is `source_ref`.)
- Columns this design needs: a name for the kind, past and entry-dependent wording, how many at once.
- Uncertain dates: `plain_count_ticks` (`types.rs:142`) reads only "year N" and "year N day D". The test worlds already contain "between year 1081 and year 1084", stored as `[first, second]`.
- `delete_type` (`types.rs:324`) ignores that a kind may allow only that type. The id would stay behind.
- `validate.rs` looks at entries only.

## Approaches
- **A. Use the tables, add the missing columns (recommended).** One small migration. The export says plainly what each value is.
- **B. No migration:** notes, status and limits as reserved keys inside `metadata`. Less work now, but hidden meaning in a field the author also fills, and a misleading export.
- **C. Relationships as entries** (a marriage has its own page). Richest, but doubles the entries and goes against ADR-0005. An author who wants it can already make an "Event" type and link to it.

## Storage: migration 0006
- `relationship_type`: `name` (filled from the forward label), `wording` (JSON, `{}`), `max_sources`, `max_targets` (NULL = any number).
- `relationship`: `status` and `notes` (text, empty).
- The six triggers are made anew with these columns. Two indexes on `revision` by `state ->> 'source_id'` and `'target_id'`, for relationship rows only, so that a page's history finds removed ones. One more on `relationship(type_id, lineage_id)`: without it, counting how often a kind is used, following a kind for circles and deleting a kind read the whole table.
- The names are filled in while the triggers are off: an upgrade isn't a change by the author.
- `wording`: `{"forward_past": "ruled", "inverse_past": "was ruled by", "by_field": {"field": "<field id>", "words": {"f": {"forward": "mother of", "inverse": "daughter of"}}}}`.
- **Export format 2:** the new columns, the published schema and `copy_structure`. `insert` (`export.rs:383`) refuses a missing column, so a format 1 file is read with the defaults filled in; otherwise every existing export would stop loading. The seven worlds are exported again.

## Core and commands
New file `crates/sws-core/src/relationships.rs`; one Tauri command of the same name for each function.
```rust
pub fn relationship_types(&self) -> Result<Vec<RelationshipType>>            // with how often each is used
pub fn save_relationship_type(&self, kind: &RelationshipType) -> Result<RelationshipType>   // empty id: new
pub fn preview_relationship_type(&self, kind: &RelationshipType) -> Result<Vec<ChangeOp>>   // what would be pointed out
pub fn delete_relationship_type(&self, id: &str) -> Result<()>               // refused while in use in any timeline
pub fn relationships(&self, timeline: &str, entry: &str) -> Result<Vec<Related>>
pub fn add_relationship(&self, timeline: &str, entry: &str, kind: &str, inverse: bool, other: &str) -> Result<Related>
pub fn update_relationship(&self, timeline: &str, entry: &str, id: &str, patch: &RelationshipPatch) -> Result<Related>
pub fn remove_relationship(&self, timeline: &str, id: &str) -> Result<()>
pub fn inherit_relationship(&self, timeline: &str, id: &str) -> Result<()>   // drops this timeline's own version
```
- `id` is the `lineage_id`. `Related` is seen from `entry`: `id`, `kind`, `inverse`, `phrase`, the other entry (id, name, type, archived), `from` and `to` as typed, their bounds (null = open), strength, status, canon status, source, notes, metadata, who claims it, `own_version`, `removed`, and `problems`.
- `RelationshipPatch`: optional `from`, `to` (text; the core alone turns it into days), strength, status, canon status, source, notes, metadata. Kind and entries don't change: remove and add instead.
- `problems` have a key each: `type`, `limit`, `from`, `to`, `dates` (start after end, or outside a life) or `metadata.<field key>`; or only `kind`, if the kind is damaged.
- `relationships_of_kind(timeline, kind, limit)` gives a few real pairs with the words of each side, for the kind editor.
- `SavedEntry.relationships_changed` tells the screen that an undo put relationships back although the entry is the same.
- `find_entries` gets an optional list of types, child types included, for choosing who.

## Rules
- **Refused:** an entry of a type that isn't allowed (an empty list allows all; child types count); an entry that isn't in the timeline; a circle in a kind that forbids them.
- **Circles:** after the write and before the commit, the core walks from the target along that kind, in this timeline and every timeline below it, because a change in Canon can close a circle in a branch. If it arrives at the source, everything is rolled back and the message names the way round. Dates and canon status don't matter: ancestors at different times are still ancestors. Claims are left out. An entry linked to itself is a circle of one. `inherit_relationship` and undo run the same check. A circle that came with an import stays editable and removable: only what the write newly shows, in this timeline or below, is checked. Switching the rule on for a kind that has a circle is refused, naming it.
- **Pointed out, but saved:** more than allowed at one moment (compared over the time each certainly lasted, so a reign that starts on the day another ends is fine; claims left out); outside the life of an entry that must exist (an open end isn't compared, KI-010); a date that can't be read; a start after the end; a kind's own field with a wrong value; a type no longer allowed. These are worked out on reading, so nothing goes stale, and shown in reading too.
- **Direction:** `directed = 0` means the same from both sides: one wording, one list of types, never together with "no circles". What is saved for the source side counts for both, and "how many sources" counts from either side. One from an entry to itself is listed once.
- **Wording:** the word for the entry's field value; else the past form if it has an end; else the plain label. A missing field or word falls back, it is never an error. Nothing about sex or grammar is built in.
- **A kind's own fields:** no links; the key and the sort can't change once a relationship has a value for them. Taking a field away keeps its values, unseen (the preview says so), and no new field can have a key that has values: it would show them as its own.
- **A damaged kind** (an import can bring one) is listed with `damaged` saying why, and its relationships with that as their only problem. It can't be changed or added to, only deleted once nothing uses it.
- **Dates:** "year N", "year N day D", or "between A and B". Stored through `plain_count_ticks` only, so KI-033 (days or seconds) is decided in one place; if it becomes seconds, that migration must include this table. Text that can't be read is kept and that end stays open; a start after the end keeps the last good dates (as `entries.rs:330-351`). An uncertain start that could be later than the end is cut off at the latest end.
- **Canon status** starts as that of the open entry and is shown only where it differs from it. **Status** is a short text ("secret", "in name only"), offered again once used. **Strength** is any number.

## On screen
- Under the article (version A, "one line each, with its own bar", chosen by the owner on 2026-12-23): a group with three or more dated lines is a block of its own, headed by the phrase and a count ("5 nobles"), with one row per line: small picture, name, a bar on one shared scale, years. Uncertain ends are striped, claimed and disputed bars striped in the accent colour, open ends fade out. All other groups share one list under "Relationships": phrase (once per group), picture, name, marks, years. Only years are written; the full dates show on pointing and on focus and are read aloud. A type is written only where it tells something. Notes, source and problems stand under the line. Where a bar would be too short to read, there are no bars. Entries in the archive stay listed, dimmed, because they still block deletion.
- While editing the entry: a line opens as a sentence with blanks and saves as you type. **Add** offers only phrases that fit the entry, then who. "New kind…" is always there.
- Right-click on a line: open, edit or archive the other entry; edit, add another like it, add any, remove, back to the parent timeline's version (if it has its own); edit the kind; picture. On a kind in the sidebar: open, new, delete.
- Kinds have their own list in the sidebar and an editor drawn as the link itself.

## Timelines
- The first change in a branch copies the row under the same `lineage_id`; Canon stays as it is.
- Removing one that is only inherited writes a tombstone; it is listed as "not in this timeline" with **Bring back**. Removing one that is the timeline's own and inherits nothing deletes the row.
- A change that changes nothing makes no version. Going back to the parent timeline's version is refused if that one isn't shown here (it starts after the branching, or an entry isn't here): the relationship would vanish.
- A tombstone goes when no timeline above it has a version left that isn't one itself. Otherwise they would block deleting the entry for good, with no screen to remove them.

## History, undo, search, deletion
- **History:** both entries' pages list "Relationships" among what a save touched. A timeline's page lists only that timeline's own changes, because only those can be undone there. They stay listed when the entry gets its own version in a branch later: the version it had until then is the first step. **Restore this version** leaves relationships as they are and says so: they belong to two pages (as archiving does today).
- **Undo** (`restore_revision` with `archiving`, `history.rs:220`) does put them back, by `lineage_id`, because row numbers are reused. Bringing back one that was removed also brings back the "not in this timeline" of the branches below that went with it. It is refused if it would close a circle, or if the kind or an entry has been deleted for good. One whose beginning is no longer in the shortened history is left as it is. It must then write only what differs: today it always calls `write_entry`, which would give a branch its own copy of the entry. The "not here" guard (`Workspace.tsx:180`) needs the same care. Removing asks nothing and shows **Undo**.
- **Search** doesn't look into relationships yet. **Duplicating** a universe and templates work once the new columns are copied.
- **Deleting** an entry keeps its refusal; the list uses the plain label from the other entry's side. `delete_type` is refused while a kind names the type: dropping the id could turn "only Laws" into "anything".
- `sws validate` also reports circles (the first for each kind and timeline) and types that aren't allowed, among the problems of entries: the app can save them, so they are no damage.

## Tests for each criterion
| Criterion | Automated | By hand |
|---|---|---|
| Kinds are data | create, change, delete; allowed types with child types; template and format 1 and 2 round trip; upgrade from version 5 | make "Parentage" in the editor |
| Everything a relationship carries | each value saved, read from both sides, exported; "between" dates; a kind's own fields | edit a reign, reopen the universe |
| Circles are refused | 1, 2 and 4 long; across a branch; switching the rule on; nothing written after a refusal; random graphs against a simple check | Edda, mother of Ysolde Orren |
| Shown on the other entry | phrase from each side, by field, past, both ways; all seven worlds | Orrenmark's "Ruled by" |

Also: undo in Canon and in a branch, tombstones, the query plans at 100,000 relationships, the 50 ms limit, keyboard and screen-reader names.

## Pull requests
1. **Core:** migration, export 2, services, rules, `validate`, history and undo. No screen.
2. **Kinds and reading:** sidebar list, kind editor, relationships on the entry page (shows the fourth criterion with the test worlds).
3. **Writing:** add, edit, remove, right-click, branches, undo message.

## Left out
Family tree and graph, view at a date, "ends when they die" (M3), editing who claims it (shown only), links as a kind's own fields, changing a field's sort once used, relationships in search, moving one to another entry, ready-made kinds, a stored list of problems (M3). A changed lifespan can bring a hidden relationship into a branch and close a circle there; only `validate` finds that.

## Questions for the owner
1. **Two rulers at once, or a reign after death: stop it or only point it out?** Recommended: point it out. Drafts and disputed histories need it; only circles and wrong types are stopped.
2. **Besides Canon or Disputed, do you want a short remark such as "secret" or "in name only"?** Recommended: yes, as free text. The issue lists a "status" next to the canon status but doesn't say what it is.
3. **Should relationships stand under the article, or in the panel on the right?** Recommended: under the article. The panel is too narrow for dates and notes; the cost is scrolling past a long article.
