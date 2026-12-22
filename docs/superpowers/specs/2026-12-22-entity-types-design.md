# Custom entity types (#8): design

**Status:** draft for owner approval, 2026-12-22. Layout: direction C (field list, inspector, live preview), picked by the owner from three mockups.

## Intent
You define the kinds of things your world has, and what each kind records, without code changes and without any built-in fictional assumptions. Types are data: they are stored in the universe, versioned, and exported with it (ADR-0004).

## Approaches considered (layout)
- A, fields table with an inspector: dense and fast, but feels technical.
- B, infobox builder: very visual, but cramped for validation rules.
- **C, split editor (chosen):** fields on the left (inherited ones locked under the parent's name), the selected field's settings in the middle, and a live infobox preview on the right. It matches the workspace's three columns.

## What you see
- **New type:** a "New type" button under Encyclopedia in the sidebar. It asks for a name and an optional parent type.
- **Edit type:** opens in its own tab, from an "Edit type" button on a category page.
  - Top bar: the type name (editable), its parent (changeable only while the type has no entries) and its entry count.
  - Left: inherited fields (read-only, showing which ancestor they come from), then the type's own fields, then "Add field". Up/down buttons reorder fields; there is no drag, so it works from the keyboard.
  - Middle, for the selected field:
    - label, key and field type;
    - type-specific settings: enum options, a reference's target type, min/max, pattern;
    - Required, Searchable (indexed), and Remove field.
  - Right: a live infobox preview, filled from the type's first entry when there is one.
  - "Review and apply": lists every change and what it will do (for example "Rename key `title` to `rank`: updates 24 entries in 2 types"). Apply runs it in one transaction after an automatic backup. Discard drops the edits.
- **Delete type:** allowed only for a type with no entries and no child types. Otherwise the reason is shown.

## Field types
| Type | Stored in `attributes` as | Settings |
|---|---|---|
| Text | string | min/max length, pattern (regex) |
| Rich text | Markdown string | max length |
| Number | number | min, max |
| Boolean | true/false | none |
| Date (interval) | `{"from": {...}, "to": {...}}` in the entered form plus ticks, on the placeholder calendar | none |
| Enum | one option key | options (key and label) |
| Reference | an entity id | target type (or any) |
| Reference list | an array of entity ids | target type, min/max count |

Required applies to every type. Measurement and attachment follow in M2, as the issue allows.

## Rules
- **Keys:** each field has a label, which you can rename freely, and a key, used in data, exports and indexes. A key is lowercase `a-z`, digits and `_`, and starts with a letter. It is made from the label when the field is created; changing it later is a migration.
- **Inheritance:**
  - A type's effective fields are its ancestors' fields followed by its own.
  - A key can't be defined twice in one chain.
  - A parent can't be set to the type itself or to one of its own descendants.
- **Validation:** one core function checks a set of attributes against a type's effective fields (required, min/max, pattern, enum membership, reference target type). It is used when entries are written (#9). Types themselves are validated too: bad regexes, min greater than max, and unknown targets are refused.
- **Indexed fields:** marking a field Searchable creates `CREATE INDEX attr_<key> ON entity_version(json_extract(attributes, '$.<key>'))`. Unmarking drops it once no type still marks that key. Keys are checked against the key rule before they reach SQL.
- **Migrations:**
  - Edits are collected as a list of operations (add, rename key, change settings, remove), previewed with counts, and applied in one transaction.
  - A backup is made first (`backups/pre-type-change-<UTC>.sqlite`).
  - On apply, the type's `schema_version` goes up, and the revision log records the change through the existing triggers.
  - A key rename or removal updates:
    - attributes on every version of the type and its child types, in all timelines;
    - `assertion.field_key`;
    - `reference.field_key`;
    - expression indexes.
  - Calculated fields, rules and saved queries don't exist yet. Each will register with the same rename/remove step when it lands. The criterion is met for what exists, and this is stated in the PR.
- **Removing a field deletes its values from entries.** The preview says how many entries, and the backup keeps them.
- **Placeholder calendar:** a plain count of years and days. Its year length is a universe setting, `calendar_year_days`.
  - The New universe form gets a "Days per year" field, defaulting to 365. Existing universes get 365 when first needed.
  - A date is entered as "year 412" or "year 412 day 30" and stored as ticks (`year * days + day`) plus the entered text.
  - It is replaced by real calendars in M3.

## Not in this issue
Writing entries (#9), measurement and attachment fields (M2), calculated fields and rules (later milestones), real calendars (M3), drag-to-reorder.

## Builder's calls
Exact copy, icons, spacing, the preview's sample values, and the operation-list data structure.
