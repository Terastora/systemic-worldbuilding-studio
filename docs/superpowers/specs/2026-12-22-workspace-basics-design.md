# Commands, shortcuts and undo (#14, first part)

**Status:** the owner said to go on after #10 on 2026-12-22. Themes and autosaving exist since #5 and #9. The accessibility and contrast check, and moving the interface's texts out of the code, follow as a second part.

## Commands
Ctrl+Shift+P opens a list of what can be done where the author is. Typing narrows it, Enter runs the chosen one. Each shows its shortcut. The right-click menu shows the same shortcuts.

## Shortcuts
"Keyboard shortcuts" in that list opens a dialog with every command that can have one. A shortcut is changed by choosing it and pressing the new keys; Backspace removes it; all can be reset. The choice is kept on this computer, like the theme.

- A shortcut needs Ctrl or Alt, or is a function key, so typing never triggers one.
- Keys the text editor uses (Ctrl+C, Ctrl+B, Ctrl+K and so on), Ctrl+Alt (AltGr on many keyboards) and keys another command has are refused, with the reason.
- None work while a dialog waits for an answer.

## Undo and redo
In a text box, Ctrl+Z is the box's own, letter by letter, as before. Anywhere else it takes back the last saved change to the open entry, whatever it was: text, a field, the name, tags, archiving. Ctrl+Y (or Ctrl+Shift+Z) brings it back.

- Built on the revision history (#10): undo restores the save before, redo the save after. Both are new changes in the history, so nothing is lost.
- The app remembers which step it is at until the entry changes in another way. A new change ends the redo steps, as everywhere.
- A message says what was undone. Right after a save, undo waits up to half a second, so the history lists what is undone as its own save.
- Each entry in each timeline has its own place.
- An entry that a timeline only inherits has nothing of its own to undo there.

## Not included
Undoing a permanent deletion, changes to types, or changes to several entries at once; removing the version a timeline gets with its first edit; commands on the start page; pictures, permanent deletion and switching timelines in the list (they stay where they are).
