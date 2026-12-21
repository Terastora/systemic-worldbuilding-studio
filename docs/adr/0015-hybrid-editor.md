# ADR-0015: Hybrid visual + Markdown editor (supersedes ADR-0009's editor choice)

**Status:** Accepted (owner decision 2026-12-21, issue #4)
**Date:** 2026-12-21
**Supersedes:** the editor part of [ADR-0009](0009-markdown-and-editor.md). ADR-0009's storage decisions still apply: Markdown storage and `swu://entity/<id>` links.

## Context
The owner wants a hybrid editor: a word-processor experience by default, with Markdown-aware editing similar to Obsidian's Live Preview. Optional Markdown source editing and Markdown keyboard shortcuts are also required. The same editor must serve long-form narratives, novels, historical chronicles, lore entries and character biographies. It must support:
- internal entity references, backlinks and embedded world data
- historical event and simulation-event references
- navigation to any entity
- stable ids independent of display names
- portable Markdown import/export with structured references preserved
- local persistence and version history
- full offline operation without AI

## Decision
- **Default mode: visual rich-text editing** with TipTap 3 (ProseMirror). Markdown input rules and shortcuts are on: `#` heading, `**bold**`, `-` list, `>` quote, and so on.
- **Optional source mode:** per document, toggle to raw Markdown in CodeMirror 6. Both modes edit the same stored Markdown.
- **Storage stays Markdown** (CommonMark + GFM). Structured nodes serialise to documented syntax:
  - entity reference: `[label](swu://entity/<id>)`
  - historical event: a normal entity reference to the event entity
  - embedded world data: `[label](swu://entity/<id>?embed=<view>)`, where `<view>` is `summary`, `card` or `field:<key>`. It renders as a live embed and degrades to a link in other Markdown tools.
  - simulation event: `[label](swu://scenario/<id>/event/<id>)`. It is clearly marked as non-canon in the UI.
- **Lossless round-trip is an acceptance requirement:**
  - Golden-file tests check that Markdown → editor → Markdown is byte-stable for every supported construct.
  - Constructs the visual editor doesn't model are preserved verbatim as raw-Markdown blocks, never dropped or rewritten.
- **Long documents:** manuscripts are trees of chapters and scenes (`document_node`), so each editor instance holds one node and novel-length works stay responsive. A continuous "manuscript view" can stitch nodes for reading.
- Reference autocomplete (`@` or `[[`) inserts id-based references; backlinks come from the `reference` table.
- Both editors sit behind one internal editor interface.

## Alternatives considered
- **CodeMirror 6 live preview only** (Obsidian's approach): lossless, but source-first rather than word-processor-first. Rejected against the owner's stated preference. Kept as the source mode.
- **Lexical:** pre-1.0.
- **Milkdown:** smaller project; the same ProseMirror round-trip caveats.

## Consequences
- Two editor dependencies (TipTap/ProseMirror and CodeMirror). Risk R7 (lossy round-trip) is now actively managed by golden tests rather than avoided.
- The encyclopedia uses the same hybrid editor for consistency (M2), so the Narrative Studio (M6) builds on proven editor code.
