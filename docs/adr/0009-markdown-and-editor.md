# ADR-0009: Markdown storage with id links; CodeMirror 6 editor

**Status:** Accepted; **editor choice superseded by [ADR-0015](0015-hybrid-editor.md)** (storage decisions remain in force)  
**Date:** 2026-12-21

## Context
Rich documentation must remain portable and links must survive renames. See [proposal §9](../m0/architecture-proposal.md#9-rich-text-and-markdown-editing).

## Decision
Bodies are stored as CommonMark + GFM. Entity links use standard link syntax with a custom scheme: `[label](swu://entity/<uuid>)`. Links are extracted into the `reference` table on save and rewritten to relative paths on Markdown export. The encyclopedia editor is CodeMirror 6 with live preview and link autocomplete. A WYSIWYG editor (TipTap 3) is re-evaluated for the Narrative Studio in M6; storage stays Markdown.

## Alternatives considered
TipTap/ProseMirror (WYSIWYG, Markdown round-trip not lossless), Lexical (pre-1.0), Milkdown (smaller project), HTML or JSON document storage (less portable).

## Consequences
CodeMirror's source moved from GitHub to its author's forge in 2026. Dependency monitoring must follow the npm packages, not GitHub. The editor sits behind an internal component interface.
