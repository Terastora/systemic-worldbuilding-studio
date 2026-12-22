# Hybrid editor: linked, formatted articles (#20)

Status: approved by the owner on 2026-12-22, with toolbar layout A.

## Why

The owner asked whether you can click a word in an article and land on its page, as on Wikipedia. Today the body is plain text: no links and no formatting. #20 makes articles read and connect like a wiki, with links that survive renames.

## Goals

- Click a linked word to open its entry; Back returns.
- Write visually by default, with Markdown shortcuts. Switch any article to its Markdown source without losing anything.
- Link by typing `[[` or `@`, or by selecting words and pressing Link (Ctrl+K). Entries are found by name or alias.
- "Linked from" shows entries whose text links here.
- Renaming an entry updates link text that used its old name, and leaves wording you chose yourself.

## Non-goals

- Live embeds (`?embed=`) and simulation-event links from ADR-0015: not in #20's criteria. They are kept exactly as written.
- Images (#24), creating an entry from an unmatched `[[name]]`, suggesting links for unlinked names, and moving links to another entry.
- Formatting or links in the summary and in rich-text infobox fields: they stay plain text.
- Opening web links. The app has no permission to launch a browser, so a web address shows as text with its URL on hover, not as a blue link.

## Anti-goals

- Rewriting Markdown the author didn't touch.
- Blue text that does nothing when clicked.
- A failed or partial parse that loses text.

## Approaches considered

ADR-0015 already fixes TipTap for visual editing, CodeMirror 6 for source and Markdown for storage. What is open is how the visual editor avoids altering the stored text.

- **1. Keep the original text of every block (recommended).** The body is split into top-level blocks (paragraph, list, table...), and each block remembers its exact source. On save, untouched blocks are written back byte for byte; only edited blocks are written fresh. A block the editor can't fully represent becomes a read-only "kept as written" block. The cost is a small conversion module of our own, built on `prosemirror-markdown` (markdown-it).
- **2. TipTap's own Markdown extension.** Less code, but it rewrites the whole document in its own style on every save (`*` lists become `-`, spacing changes). That fails the byte-stable criterion.
- **3. Always convert, and accept only text that survives conversion.** Safe, but an article containing one unusual construct would open in source mode only.

## What you see

Mockup: `hybrid-editor-mockup.html`, kept in the session notes folder outside the repo.

- **Reading**: headings, bold, lists, quotes and tables are rendered. Entity links are blue and clickable, by mouse or by Tab and Enter. Hovering shows the entry's name and summary. A link to an entry that is archived, deleted or absent from this timeline is grey and dashed; hovering says why, and it does not open.
- **Editing**: the article stays in place.
  - **A. Toolbar (chosen)**: a slim bar above the text with bold, italic, heading, list, quote, table and Link, plus the Visual / Markdown switch.
  - **B. On selection**: the bar holds only the switch; formatting tools appear beside selected text.
- **Linking**: `[[` or `@` opens a list of up to eight matches, showing the type and any alias that matched. Arrow keys and Enter choose; Esc closes and leaves what you typed. With words selected, Link keeps those words as the link text.
- **An existing link while editing**: clicking it shows the target's name with Open and Unlink. Ctrl+click opens it directly.
- **Markdown**: the stored text, with the same link list. The choice is remembered per entry until the app closes.
- **Tables**: cells are editable, Tab in the last cell adds a row, and the toolbar inserts a new table. Removing rows or columns is done in Markdown.
- **Unsupported Markdown** (HTML, images, footnotes): a framed block labelled "Kept exactly as written", editable in Markdown mode.

## Round-trip rule

- Supported: paragraphs, headings, bold, italic, strikethrough, inline and fenced code, links, nested bullet, numbered and task lists, quotes, rules, hard breaks and GFM tables.
- Every byte of the body belongs to exactly one block's source or to a gap between blocks. Reference definitions, which the parser consumes silently, therefore stay in place.
- A block is supported only if parsing it, writing it and parsing it again gives the same document. Otherwise the whole block is kept as written.
- What the parser reads but would drop also keeps a block as written: link definitions inside a quote or list, and alerts (`> [!NOTE]`). A table row with more cells than the header is not dropped: the table is shown wider.
- An edited block is written in the most readable form that reads back the same; harder cases escape more, or write a letter beside a marker as a character reference (`&#x61;`).
- Footnote marks are plain text in the editor and stay `[^1]` in Markdown.
- Opening an article, switching modes or pressing Done without editing never changes the body or queues a save.
- Line endings are kept.

## Core (`sws-core`)

- Links are read from Markdown with `pulldown-cmark` (a new dependency, offline, no default features), so text inside code is never mistaken for a link.
- `update_entry`, in its existing transaction:
  - when the body changes, replaces the version's `body_link` rows with one per linked entry that exists. Unknown ids are ignored in the table and kept in the text;
  - on the first edit in an alternate timeline, copies the source version's body and mention references to the new version;
  - when the name changes, rewrites links whose text equals the old name, in every stored body whose timeline sees the renamed version (that timeline, and alternates that inherit the name). Text is escaped, so a name such as `The [Old] King` works.
- Reading an entry whose body is inherited from a parent timeline shows the target's name in the selected timeline by the same equality rule. The parent's stored text is not changed.
- A name is saved when you leave the name box, press Done, change page or close, instead of on every pause. Otherwise typing "Ilse Varn" into "Ilse Voss" would pass through "Ilse", and links deliberately worded "Ilse" would be captured. The trade-off: a crash while the cursor is in the name box loses that name edit. A blank name leaves link text as it was.
- `find_entries(timeline, text)`: up to eight live entries by name or alias, using the existing full-text index (names and aliases only, last word as a prefix) and the shared timeline resolution.
- `Entry` gains the link targets visible in this timeline (id, name, summary), for hover text and grey links.
- New queries get query-plan guards.

**Existing data.** The scratch universe has four `body_link` rows, but none of those bodies contains a link: the rows were seeded by hand. The first body edit of such an entry removes its row, because the text is now the source of truth.

## Safety

- The editor builds the page from its own list of allowed elements. Stored text never becomes HTML, so scripts, event handlers and `javascript:` addresses have nothing to run in.
- Link clicks never navigate the window. The content security policy and app permissions don't change.
- If the visual editor fails to load a body, the article opens in Markdown.

## Structure

- `app/ui/src/markdown.ts`: blocks to editor document and back.
- `app/ui/src/BodyEditor.tsx`: one component for reading, visual and source, taking the Markdown and reporting changes. `EntryEditor.tsx` keeps the draft and save queue.
- New UI packages, all MIT: TipTap 3 (`core`, `pm`, `react`, `starter-kit`, `extension-list`, `extension-table`), `prosemirror-markdown` and CodeMirror 6. Read mode uses the same component, so an article looks the same in both modes.

## Tests for each acceptance criterion

| Criterion | Proof |
|---|---|
| Visual by default, input rules, shortcuts | UI tests; manual run |
| Markdown mode loses nothing | UI test switching both ways; manual run |
| Byte-stable round-trip | Golden files, one per construct plus a mixed article; each also with one block edited, checking the others' bytes |
| Unsupported kept verbatim | Golden files for HTML, images, footnotes and reference definitions |
| `swu://` links, autocomplete | Core tests for name, alias, archived and timeline; UI tests for `[[`, `@`, Ctrl+K |
| References and backlinks | Core tests including code blocks, removal, and first edit in an alternate timeline |
| Rename | Core tests: old-name text updates, custom text doesn't, special characters, inherited bodies |
| No script execution | UI tests with script tags, handlers and `javascript:` links |

Typing `[[`, Enter and Ctrl+K cannot be driven by the background app tools, so those manual steps need the owner or foreground control. The PR will state which were done.

## Left to the builder

Exact spacing and icons, the wording of hover text, and how the finder ranks equal matches.
