# Hybrid Editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Articles with formatting and clickable entity links that survive renames, edited visually or as Markdown without altering untouched text (#20).

**Architecture:** The core reads links from Markdown with `pulldown-cmark`, keeps `body_link` reference rows in step and rewrites link text on rename. The UI splits a body into top-level blocks that remember their exact source; TipTap edits the blocks and only changed ones are written fresh.

**Tech Stack:** Rust, rusqlite, pulldown-cmark; React 19, TipTap 3, prosemirror-markdown (markdown-it), CodeMirror 6, Vitest.

**Spec:** [2026-12-22-hybrid-editor-design.md](../specs/2026-12-22-hybrid-editor-design.md)

## Global Constraints

- Links are stored as `[label](swu://entity/<id>)`. No network, no new Tauri permission, no CSP change.
- Opening, switching modes or Done without an edit never changes the body or queues a save.
- Stored text never becomes HTML; links never carry an `href` in the page.
- Test only with scratch universes, never `World`.
- Every timeline read goes through `resolve::resolved`; every new query has a plan guard.

## Review Focus

- Name typed through a shorter name ("Ilse Varn" to "Ilse" to "Ilse Voss"): custom "Ilse" links stay. (Task 3)
- A link whose own label is its definition (`[Ilse Varn]` + `[Ilse Varn]: swu://...`): a rename must not break it. (Task 1)
- Undo back to the original text: the original bytes return. (Task 2)
- New text typed after an unclosed code fence: it stays outside the code. (Task 2)
- Open a link straight after inserting it: the target already lists the backlink. (Task 3)

### Task 1: Core links

**Files:** create `crates/sws-core/src/links.rs`, `crates/sws-core/tests/links.rs`; modify `entries.rs`, `browse.rs`, `lib.rs`, `resolve/plans.rs`, `app/src-tauri/src/main.rs`.

**Interfaces (produces):**
- `links::targets(body: &str) -> Vec<String>`: distinct entity ids in order.
- `links::relabel(body: &str, rename: impl Fn(&str, &str) -> Option<String>) -> Option<String>`: `rename(id, label)` gives a new label; `None` when nothing changed.
- `LinkTarget { id, name, summary, type_name, aliases }`, `Entry.links: Vec<LinkTarget>`.
- `Universe::find_entries(&self, timeline: &str, text: &str) -> Result<Vec<LinkTarget>, CoreError>`, command `find_entries`.

- [ ] Failing tests: extraction (code ignored, reference style, `?embed=`), backlinks added and removed on save, unknown ids kept in text, first alternate edit copies references, rename (equal, custom, special characters, bold, shortcut, alternates that inherit), inherited body shown with this timeline's name, finder by name, alias, prefix, timeline, archived, punctuation.
- [ ] Implement; add "find entries" and "link targets by id" to the plan guards.
- [ ] `cargo test --workspace`, clippy, fmt; commit with regenerated bindings.

### Task 2: Lossless conversion

**Files:** create `app/ui/src/markdown.ts`, `app/ui/src/markdown.test.ts`.

**Interfaces (produces):**
- `extensions`: the TipTap extensions both editor and tests use.
- `converter(schema) -> { load(md): Loaded; save(doc, loaded, originals): string }` with `Loaded { doc, src: string[], gaps: string[], eol }`.
- `entityId(href) -> string | null`, `escapeLabel(name) -> string`.

- [ ] Failing golden tests: each construct is byte-stable untouched, and stable when written fresh; a mixed article with one edited block keeps every other byte; HTML, images, footnotes and definitions stay raw; CRLF; undo; unclosed fence.
- [ ] Implement; run `npx vitest run markdown`; commit.

### Task 3: Editor UI

**Files:** create `app/ui/src/BodyEditor.tsx`, `app/ui/src/BodyEditor.test.tsx`; modify `EntryEditor.tsx`, `Workspace.tsx`, `api.ts`, `theme.css` and existing tests.

**Interfaces (consumes):** Task 1's `LinkTarget`, `find_entries`; Task 2's converter.
**Produces:** `<BodyEditor value editing source links onChange onBlur onOpen />`.

- [ ] Failing tests: links open in read mode by click and Enter; missing targets don't; `[[`, `@`, Ctrl+K insert `swu://` links; Esc keeps the text; Unlink; Markdown toggle both ways without a save; input rule; toolbar; hostile Markdown runs nothing; the name saves on leaving the box; a page loads after waiting saves.
- [ ] Implement toolbar A; run all UI tests and `tsc`; commit.

### Task 4: Prove and ship

- [ ] All CI commands, release build, manual run on a copy of the scratch universe, logged.
- [ ] Independent review; fix Critical and Important with tests, log minors.
- [ ] CHANGELOG, KNOWN_ISSUES, manual test log, PR.
