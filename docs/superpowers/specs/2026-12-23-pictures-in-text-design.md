# Pictures in the text

An entry's pictures can stand anywhere in its article, moved by dragging, with the text flowing around them. The
**Pictures** section under the article stays as it is and lists every picture, also those in the text.

## Storage
- A paragraph of its own, at the top level of the article: `![caption](swu://asset/<sha256> "right 40%")`. No migration.
- The title holds a side (`left`, `right`, `middle`, `full`) and a width in % of the text column (15–100). Without a
  side: middle. Without a width: 40 beside the text, 60 in the middle. `full` ignores the width but keeps it.
- Other words in the title, formatting in the caption and the way it was written stay as they are until that part is
  changed (ADR-0015's rules, unchanged): the editor's node holds the caption's source and the title, not what it made of them.
- Only `swu://asset/` with a whole checksum is drawn. Web pictures, pictures inside a line, a list or a quote stay
  "kept exactly as written". Nothing is ever fetched.

## How the text goes round
- Left and right: beside the text, up to 60 % wide. Wider ones stand alone at their side, as too little room is left.
- A picture always starts below the one before it, whichever side that has.
- Headings and paragraphs flow beside it. Lists and quotes keep their shape as a whole beside it. Tables, code and
  kept-as-written blocks stand beside it if 20rem are left, else below it.
- The article holds its pictures: nothing sticks out into Pictures or Relationships.
- In a column under 480px every picture is full width. That is only shown so, not stored.
- A picture in the text always shows whole: what **Adjust** sets for cards, rounds and headers doesn't change it.
- The frame has the picture's shape; one too small for it is enlarged by half at most and stands on the drawn map, as in the gallery.

## Caption
Written under the picture, it belongs to that place. Left empty, the caption from **Pictures** shows. Changing one never changes the other.

## Writing
- Into the text: drop or paste a file (it is attached too), drag one from Pictures, or **Place in the text**, which puts
  it before the paragraph with the cursor. Files dropped anywhere else are only attached, as before.
- Moving: drag it. A line shows between which paragraphs it lands, an outline how large and on which side: the left
  third of the column, the middle or the right third. Over another picture: above or below that one.
- Size: drag the edge that faces the text, or the corner; or + and −, 5 % each. Resizing a full one puts it in the middle.
- Keys on a chosen picture: Alt+↑↓ past a paragraph, Alt+←→ to the next side, + −, Enter goes on writing below it, Delete takes it out.
- A bar on the chosen picture, and everything in the right-click menu. In reading, a change from the menu opens the editing.
- One change is one step of the editor's undo.

## Removed pictures
- Taking a picture out of the text leaves it in Pictures. Removing it from the entry leaves its line in the text, and says so:
  it is still drawn as long as its file is stored, and while editing a quiet line offers to take it out or to add it again.
- If the file can't be found, its place says "This picture was removed".
- A file counts as used while any article in any timeline mentions it, or any kept history of an entry that still exists.
  So one that was ever in a text stays until the older history is deleted.
- Pasting a picture from another entry attaches it here too.

## Elsewhere
- Search excerpts leave out the address and the `!`. The index already leaves out the address, not the title's words: a
  search for "left" finds articles with a picture on the left (changing the index needs a migration).
- `validate` names an article with a picture that isn't stored. An export without history has the files texts mention.
- The copy of the entries as text files has no pictures: the line becomes *Picture: caption*.
- History draws them in the texts it compares.
- In Markdown mode, Place in the text and pasting put the line before the paragraph, list, table or code with the cursor,
  dropping before the one it was dropped on.
- A dropped or pasted file is placed when it is stored. Until then its place moves with the text; when it comes, the
  cursor and the page stay where they are. If that text was closed meanwhile, the app says that it was only attached.
- Pictures pasted with text into a table go after the table.
