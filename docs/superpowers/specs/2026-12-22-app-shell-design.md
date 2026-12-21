# App shell: hybrid layout (direction C): design

**Status:** approved by the owner 2026-12-22. The owner said the bare form UI "looks nothing like a proper worldbuilding tool", named World Anvil and Obsidian as references, and picked direction C from three mockups. This pulls the shell part of #14 forward.

## Intent
The app should look and feel like a worldbuilding tool from now on, so every later feature lands in a real workspace. The look is inspired by those tools; their branding and visuals are not copied.

## Layout (direction C)
- **Start screen.** A restyled universe list: cards with the name, folder and last opened, and the row actions from #7. "New universe" and "Open a folder" panels sit beside it.
- **Workspace** (when a universe is open):
  - **Top bar:** universe name, a filter box ("Search or jump to…": filters the sidebar now; full search is #11), the timeline switcher (lists the universe's timelines, Canon by default), the theme toggle, and Close.
  - **Left sidebar:**
    - *Encyclopedia:* one entry per entity type, with its entry count, expandable to its entries.
    - *Tools:* Timeline, Maps and Graph, shown as "coming" until their milestones.
  - **Centre:** tabs. An overview tab for the universe, plus one tab per opened entry.
    - Articles use a serif title, a subtitle with the type and canon status, the summary, and the body text. The body is plain until the editor arrives (#20).
  - **Right panel:** the infobox for the open entry: lifespan (when dated), attributes from the type's fields, and "Linked from" (backlinks from `reference`). For the overview, it shows universe details instead.
- **Themes.** Dark by default, light available; all colours come from CSS variables.
- **Offline.** System fonts only: a serif stack for article titles and system-ui for the interface. Icons come from a bundled icon package (`lucide-react`), with no network use.

## Data
The workspace reads real data through new read-only core queries, all resolved in the selected timeline with the #6 `resolve` function:
- categories (types and counts);
- entries of a type;
- one entry (version, type and backlinks);
- timelines.

There is no editing yet. Creating types and entries is #8 and #9, so a new universe shows inviting empty states.

## Non-goals
- Editing.
- Full-text search.
- The graph, timeline and map views.
- Tab persistence across restarts.
- Keyboard shortcuts, which stay in #14.

## Left to the builder
Exact spacing, colours within the theme variables, and icon choice.
