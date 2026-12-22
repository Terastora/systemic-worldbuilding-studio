# Chart: a new look for the whole app

**Status:** direction and screens approved by the owner on 2026-12-22 (chosen over two others, "Folio" and "Gallery").

## Why
The owner found the interface generic and asked for a premium, high-quality look. The dark grey panels with gold accents could belong to any app.

## What it is
- Every universe, type and entry sits under its own drawn map: contour lines, deep sea, a coral coastline.
- The map is decoration, drawn from the page's permanent id, so a rename never changes it. It is made by a formula on this machine: no AI, no network, not real geography.
- **Next (#24):** a picture the author uploads replaces the map at the top of its page and on its card. The map is what shows when there is no picture.
- Colours: deep sea blue and coral in the dark theme; sand, pale water and brick red in the light one.
- Type: a DIN-style face for names and controls (Bahnschrift on Windows, bundled Barlow Semi Condensed elsewhere), a book face for summaries, the system face for reading text.

## Screens
Start page (universe tiles, the most recent one large), overview (type tiles), type page (entry cards), reading, editing, type editor. The sidebar and details panel float on the page instead of sitting in boxes; the page scrolls under the top bar.

## Constraints
- Same controls, names and behaviour as before: this changes looks and layout only. Existing tests keep passing without weakening them.
- Text stays readable on the map: the map fades behind the sidebar, tabs and body text. Contrast of at least 4.5:1 for text in both themes.
- Maps are drawn only when on screen, and quickly enough not to delay opening a page.
- No new permissions, no network.

## Not included
Uploading images (#24), any new feature, and Timeline, Maps and Graph, which stay marked as coming later.
