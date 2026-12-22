# Keyboard, screen readers, contrast and texts (#14, second part)

**Status:** the owner asked for it on 2026-12-22, to follow [commands, shortcuts and undo](2026-12-22-workspace-basics-design.md).

## Keyboard
Everything a mouse can do has a way by keyboard. What was missing:

- "Skip to the page", before the top bar and the sidebar, goes past both. Opening a universe starts in the page already.
- When a page replaces the one the author was in (a card opened, a tab closed, editing ended), the focus moves to the new page instead of being lost. Opening from the sidebar leaves it in the sidebar.
- Every dialog takes the focus, keeps it, closes with Esc and gives it back. The question before deleting an entry didn't. The review of a type's changes is a part of its page: it does the same but doesn't hold the focus.
- Home and End work in the right-click menu. Esc in a link's popup returns to the text.

## Screen readers
- The open pages are a list with the current one marked. They were marked up as tabs, which can't hold close buttons and promise arrow keys.
- The current entry in the sidebar and the chosen field in the type editor are marked, not only coloured.
- Links in an article are underlined, not only coloured, and buttons are read out with the words they show.
- A page is announced when it opens. A box with a problem says so and reads its message; required fields say they are.
- The headings in the sidebar and details panel are real headings.

## Contrast
- Text: 4.5:1, or 3:1 when large, in both themes, on flat colours and over the drawn maps. Over the author's own pictures the shading does what it can.
- Edges of text boxes and lists, and the focus ring: 3:1. The edges get a stronger colour.
- Windows' own high-contrast themes replace the app's colours; what is chosen is then outlined.

## Texts
All of the interface's words move to `app/ui/src/texts.ts`, grouped by screen; those with numbers or names in them are functions, so another language can have its own word order and plurals. No translation library: there is one language, and a second one can be a second object of the same type.

Messages that come from the core (errors, what a save changed) stay there. Each error already carries a kind the interface could translate by; that waits for a second language.

## How it is kept that way
- A test reads the source and fails on words outside `texts.ts`, and on texts nothing uses.
- axe-core, a checker used only in tests, runs over every screen and dialog.
- A test computes the contrast of the theme's colours.

## Not included
Translations; a larger-text setting; tests with a real screen reader (nobody here to judge them; the tree a reader gets is checked instead).
