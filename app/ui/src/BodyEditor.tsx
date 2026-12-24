import { autocompletion, completionKeymap, type CompletionContext } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { EditorState } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import { type EditorState as DocState, TextSelection, type Transaction } from "@tiptap/pm/state";
import { selectedRect } from "@tiptap/pm/tables";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import { type Editor, EditorContent, useEditor, useEditorState } from "@tiptap/react";
import { Bold, ExternalLink, Heading2, Heading3, Italic, Link2, Link2Off, List, Plus, Quote, Table, Trash2 } from "lucide-react";
import { type ReactNode, type RefObject, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState } from "react";
import { findEntries, type LinkTarget } from "./api";
import { converter, entityHref, entityId, escapeLabel, extensions, lineBefore, type Loaded, pictureMarkdown, smallExtensions } from "./markdown";
import { Picture, withLook } from "./placed";
import { PictureArea, type Pictures, ShownPicture } from "./PlacedPicture";
import { FIRST } from "./placing";
import { named } from "./shown";
import { T } from "./texts";

type Props = {
  value: string;
  editing: boolean;
  /** Whether to edit the Markdown itself rather than the formatted text. */
  source: boolean;
  onSource: (on: boolean) => void;
  timeline: string;
  /** The linked entries that can be opened here. */
  links: LinkTarget[];
  onChange: (md: string) => void;
  onBlur: () => void;
  onOpen: (e: { id: string; name: string }) => void;
  /** Tells the author that what is on screen can't be saved. */
  onProblem: (message: string | null) => void;
  pictures: Pictures;
};
/** The same document, with its pictures as the page shows them. */
const shownExtensions = extensions.map((e) => (e === Picture ? ShownPicture : e));
type Rect = { left: number; top: number; bottom: number };

const GONE = T.body.gone;
const nameOf = (t: LinkTarget) => named(t.name.trim() || t.aliases[0] || "");
/** The words a new link gets in the text; they are saved, so never the stand-in for a missing name. */
const linkText = (t: LinkTarget) => t.name.trim() || t.aliases[0] || T.common.untitled;
const hint = (t: LinkTarget) => [`${nameOf(t)} · ${t.type_name}`, t.summary].filter(Boolean).join("\n");

/**
 * An article's text (ADR-0015): the same formatted view for reading and editing, or its Markdown source.
 * Text the author doesn't touch keeps its exact Markdown (see markdown.ts).
 */
export default function BodyEditor(props: Props) {
  const { editing, source, onSource } = props;
  // Text the visual editor fails to load is still readable and editable as Markdown.
  const [unreadable, setUnreadable] = useState(false);
  const asSource = unreadable || (editing && source);
  const mode = (on: boolean, label: string) => (
    <button type="button" aria-pressed={asSource === on} aria-disabled={unreadable && !on} onClick={() => !unreadable && onSource(on)}>
      {label}
    </button>
  );
  const switcher = (
    <span className="segmented" role="group" aria-label={T.body.mode}>
      {mode(false, T.body.visual)}
      {mode(true, T.body.markdown)}
    </span>
  );
  return asSource ? (
    <>
      {editing && (
        <div className="editor-bar">
          <small>{unreadable ? T.body.onlySource : T.body.asStored}</small>
          {switcher}
        </div>
      )}
      <SourceEditor {...props} />
    </>
  ) : (
    <VisualEditor {...props} switcher={switcher} onUnreadable={() => setUnreadable(true)} />
  );
}

type SmallProps = Pick<Props, "value" | "editing" | "timeline" | "links" | "onChange" | "onBlur" | "onProblem"> & {
  /** Without it links are only marked. */
  onOpen?: Props["onOpen"];
  /** What the box is called, and what else is said of it. */
  attrs: Record<string, string>;
  /** Only one line. */
  line?: boolean;
  /** Stands in the empty box. */
  hint?: string;
};
/** A few lines of formatted text in a page's facts: the article's editor without its tools. */
export function SmallText({ attrs, line, hint, ...props }: SmallProps) {
  const { value, editing, onChange, onBlur } = props;
  /** The text that formatting would change or hide. It stays plain, while it is typed in too. */
  const [plain, setPlain] = useState<string | null>(null);
  if (plain !== null && editing) return <textarea {...attrs} rows={3} value={value} onKeyDown={(e) => line && e.key === "Enter" && e.preventDefault()} onChange={(e) => onChange(e.target.value)} onBlur={onBlur} />;
  if (plain === value) return <span className="as-typed">{value}</span>;
  return (
    <div className="small-text" data-hint={editing && !value ? hint : undefined}>
      <VisualEditor {...props} small={{ attrs, line }} onUnreadable={() => setPlain(value)} />
    </div>
  );
}

/** Marks links as openable, leading nowhere here, or web addresses (which the app never opens). */
function linkDecorations(state: DocState, find: (id: string) => LinkTarget | undefined, editing: boolean) {
  const found: Decoration[] = [];
  state.doc.descendants((node, pos) => {
    const href: string | undefined = node.marks.find((m) => m.type.name === "link")?.attrs.href;
    if (href === undefined) return;
    const id = entityId(href);
    const target = id ? find(id) : undefined;
    const look = target
      ? { class: "live", title: hint(target), ...(editing ? {} : { role: "link", tabindex: "0" }) }
      : id
        ? { class: "gone", title: GONE }
        : { class: "web", title: href };
    found.push(Decoration.inline(pos, pos + node.nodeSize, look));
  });
  return DecorationSet.create(state.doc, found);
}

type Finding = { from: number; to: number; query: string; rect: Rect; typed: "[[" | "@" | null };

/** The link being typed before the cursor, `[[name` or `@name`. */
function typedLink(editor: Editor): Omit<Finding, "rect"> | null {
  const { empty, $from } = editor.state.selection;
  if (!empty || !$from.parent.isTextblock || $from.parent.type.spec.code || editor.isActive("code")) return null;
  const text = $from.parent.textBetween(0, $from.parentOffset, "\ufffc", "\ufffc");
  const m = /(\[\[|(?<![^\s(“"'—-])@)([^[\]@\ufffc]{0,60})$/.exec(text);
  return m && { from: $from.start() + m.index, to: $from.pos, query: m[2], typed: m[1] as "[[" | "@" };
}

function VisualEditor({ value, editing, timeline, links, onChange, onBlur, onOpen, onProblem, pictures, switcher, small, onUnreadable }: Omit<Props, "source" | "onSource" | "pictures" | "onOpen"> & { onOpen?: Props["onOpen"]; pictures?: Pictures; switcher?: ReactNode; small?: Pick<SmallProps, "attrs" | "line">; onUnreadable: () => void }) {
  const loaded = useRef<{ from: Loaded; originals: readonly Editor["state"]["doc"][]; text: string } | null>(null);
  // Entries linked since the last save, which `links` doesn't list yet.
  const picked = useRef(new Map<string, LinkTarget>());
  const find = (id: string) => links.find((l) => l.id === id) ?? picked.current.get(id);
  const [finding, setFinding] = useState<Finding | null>(null);
  const [link, setLink] = useState<{ href: string; pos: number; rect: Rect; byKey: boolean } | null>(null);
  const keys = useRef<((e: KeyboardEvent) => boolean) | null>(null);
  /** Where Esc closed the finder; it stays closed for that `[[`. */
  const dismissed = useRef<number | null>(null);

  const detect = (editor: Editor, typing: boolean) => {
    const typed = typedLink(editor);
    if (!typed) dismissed.current = null;
    if (!typed || typed.from === dismissed.current) return setFinding((f) => (f && f.typed ? null : f));
    const rect = editor.view.coordsAtPos(typed.from);
    setFinding((f) => (typing || f?.typed ? { ...typed, rect } : f));
  };
  const editor = useEditor({
    extensions: small ? smallExtensions : shownExtensions,
    editable: editing,
    injectCSS: false,
    editorProps: {
      attributes: {
        class: `doc${small ? " small" : ""}`,
        ...(small ? editing && { ...small.attrs, role: "textbox" } : { "aria-label": T.body.body, role: editing ? "textbox" : "document" }),
      },
      decorations: (state) => linkDecorations(state, find, editing || !onOpen),
      handleKeyDown: (_view, e) => {
        if (keys.current?.(e)) return true;
        if (e.key === "Escape") setLink(null);
        if (e.key === "Enter" && small?.line) return true;
        // A Markdown heading or table cell is a single line.
        if (e.key === "Enter" && (e.shiftKey || e.ctrlKey) && (editor.isActive("heading") || editor.isActive("table"))) return true;
        if (e.key === "Enter" && nextRow(editor)) return true;
        if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "k") {
          startLink();
          return true;
        }
        return false;
      },
    },
    onUpdate: ({ editor }) => {
      const l = loaded.current;
      if (!l) return;
      setLink(null);
      let text: string;
      try {
        text = md.save(editor.state.doc, l.from, l.originals as never);
      } catch {
        unwritten.current = true;
        return onProblem(T.body.cannotWrite);
      }
      written();
      if (text !== l.text) {
        l.text = text;
        onChange(text);
      }
      detect(editor, true);
    },
    onSelectionUpdate: ({ editor }) => {
      setLink(null);
      detect(editor, false);
    },
    onBlur: () => {
      setFinding((f) => (f?.typed ? null : f));
      onBlur();
    },
  });
  /** Its last change is only on the screen. */
  const unwritten = useRef(false);
  const written = () => {
    if (unwritten.current) onProblem(null);
    unwritten.current = false;
  };
  // With the editor goes what was only in it.
  useEffect(() => written, []);
  const md = useMemo(() => converter(editor.schema), [editor]);

  useLayoutEffect(() => {
    if (loaded.current?.text === value) return;
    try {
      const from = md.load(value);
      const { state, view } = editor;
      view.dispatch(state.tr.replaceWith(0, state.doc.content.size, from.doc.content).setMeta("addToHistory", false).setMeta("preventUpdate", true));
      // A page opens with the cursor at its start; new text for the one already open (this entry was renamed) leaves it in place.
      editor.commands.setTextSelection(loaded.current ? state.selection.from : 0);
      loaded.current = { from, originals: editor.state.doc.children.slice(0, from.src.length), text: value };
      written();
    } catch {
      onUnreadable();
    }
  }, [editor, value]);
  useLayoutEffect(() => {
    editor.setEditable(editing, false);
    setFinding(null);
    setLink(null);
  }, [editor, editing]);
  // Links are drawn again when what they point at becomes known.
  useEffect(() => editor.view.dispatch(editor.state.tr), [editor, links, editing]);

  const startLink = () => {
    const { from, to, empty } = editor.state.selection;
    const inside = empty && editor.isActive("link") && editor.view.domAtPos(from).node.parentElement?.closest("[data-href]");
    if (inside) return activate(inside, false, true);
    setLink(null);
    setFinding({ from, to, query: editor.state.doc.textBetween(from, to, " ").trim(), rect: editor.view.coordsAtPos(from), typed: null });
  };
  const pick = (t: LinkTarget) => {
    if (!finding) return;
    picked.current.set(t.id, t);
    const { from, to, typed } = finding;
    const mark = editor.schema.marks.link.create({ href: entityHref(t.id) });
    setFinding(null);
    editor
      .chain()
      .focus()
      .command(({ tr, state }) => {
        if (typed || from === to) tr.replaceWith(from, to, state.schema.text(linkText(t), mark.addToSet(state.doc.resolve(from).marks().filter((m) => m.type.name !== "link"))));
        else tr.addMark(from, to, mark);
        return true;
      })
      .setTextSelection(typed || from === to ? from + linkText(t).length : to)
      .run();
  };
  const closeFinder = () => {
    if (finding?.typed) dismissed.current = finding.from;
    setFinding(null);
    if (!finding?.typed) editor.commands.focus();
  };
  const activate = (el: Element, follow: boolean, byKey = false) => {
    const href = el.getAttribute("data-href") ?? "";
    const id = entityId(href);
    const target = id ? find(id) : undefined;
    if (follow) {
      if (target) onOpen?.({ id: target.id, name: target.name });
    } else setLink({ href, pos: editor.view.posAtDOM(el, 0), rect: el.getBoundingClientRect(), byKey });
  };
  const linkTarget = link && (entityId(link.href) ? find(entityId(link.href)!) : undefined);

  const content = (
    <EditorContent
      editor={editor}
      className={editing && !small ? "body-editor" : undefined}
      onClick={(e) => {
        const el = (e.target as Element).closest("[data-href]");
        if (el) activate(el, !editing || e.ctrlKey || e.metaKey);
        else setLink(null);
      }}
      onKeyDown={(e) => {
        const el = !editing && e.key === "Enter" && (e.target as Element).closest("[data-href]");
        if (el) activate(el, true);
      }}
    />
  );

  return (
    <>
      {editing && !small && (
        <div className="editor-bar">
          <Tools editor={editor} onLink={startLink} />
          {switcher}
        </div>
      )}
      {pictures ? <PictureArea editor={editor} editing={editing} pictures={pictures}>{content}</PictureArea> : content}
      {finding && (
        <Finder key={finding.typed ?? "selection"} finding={finding} timeline={timeline} keys={keys} onPick={pick} onClose={closeFinder} />
      )}
      {link && (
        <Popup
          rect={link.rect}
          onClose={(esc) => {
            setLink(null);
            if (esc) editor.view.focus();
          }}
          className="link-popup"
        >
          {linkTarget ? (
            <>
              <strong>{nameOf(linkTarget)}</strong> <small>{linkTarget.type_name}</small>
              <button type="button" className="ghost" autoFocus title={T.body.linkOpens} onClick={() => onOpen?.({ id: linkTarget.id, name: linkTarget.name })}>
                <ExternalLink size={14} aria-hidden="true" /> {T.common.open}
              </button>
            </>
          ) : (
            <small>{entityId(link.href) ? GONE : link.href}</small>
          )}
          <button
            type="button"
            className="ghost"
            autoFocus={!linkTarget && link.byKey} // a click may be there to edit the link's text
            onClick={() => {
              setLink(null);
              editor.chain().focus().setTextSelection(link.pos).extendMarkRange("link", { href: link.href }).unsetMark("link").run();
            }}
          >
            <Link2Off size={14} aria-hidden="true" /> {T.body.unlink}
          </button>
        </Popup>
      )}
    </>
  );
}

/** The table around the cursor (its depth) and the cursor's row and column in it. */
function cellAt(editor: Editor) {
  const { $from } = editor.state.selection;
  let d = $from.depth;
  while (d && $from.node(d).type.name !== "table") d--;
  return d ? { table: $from.before(d), rows: $from.node(d).childCount, row: $from.index(d), column: $from.index(d + 1) } : null;
}

/** Puts the cursor at the end of a cell's text, or of the nearest cell there is. */
function moveToCell(tr: Transaction, tableAt: number, row: number, column: number) {
  const table = tr.doc.nodeAt(tableAt);
  if (table?.type.name !== "table") return true;
  const r = Math.min(row, table.childCount - 1);
  const c = Math.min(column, table.child(r).childCount - 1);
  let at = tableAt + 2;
  for (let i = 0; i < r; i++) at += table.child(i).nodeSize;
  for (let i = 0; i < c; i++) at += table.child(r).child(i).nodeSize;
  tr.setSelection(TextSelection.near(tr.doc.resolve(at + table.child(r).child(c).content.size), -1));
  return true;
}

/** Moves to the cell below, as in a spreadsheet, adding a row after the last. */
function nextRow(editor: Editor): boolean {
  const cell = cellAt(editor);
  if (!cell) return false;
  const chain = editor.chain();
  if (cell.row === cell.rows - 1) chain.addRowAfter();
  return chain.command(({ tr }) => moveToCell(tr, cell.table, cell.row + 1, cell.column)).scrollIntoView().run();
}

/** Removes the row or column at the cursor, which stays in the same place in the table. */
function removeFromTable(editor: Editor, what: "deleteRow" | "deleteColumn") {
  const cell = cellAt(editor);
  if (!cell) return;
  const { top, bottom, left, right, map } = selectedRect(editor.state);
  if (what === "deleteRow" ? bottom - top === map.height : right - left === map.width) editor.chain().focus().deleteTable().run();
  else editor.chain().focus()[what]().command(({ tr }) => moveToCell(tr, cell.table, cell.row, cell.column)).run();
}

function Tools({ editor, onLink }: { editor: Editor; onLink: () => void }) {
  const on = useEditorState({
    editor,
    selector: ({ editor: e }) => ({
      bold: e.isActive("bold"),
      italic: e.isActive("italic"),
      heading: e.isActive("heading") && !e.isActive("heading", { level: 3 }),
      subheading: e.isActive("heading", { level: 3 }),
      list: e.isActive("bulletList"),
      quote: e.isActive("blockquote"),
      table: e.isActive("table"),
    }),
  });
  const run = () => editor.chain().focus();
  const [sizing, setSizing] = useState<Rect | null>(null);
  const row = useRef<HTMLSpanElement>(null);
  const small = (label: string, text: string, Icon: typeof Bold, act: () => unknown) => (
    <button type="button" className="ghost" aria-label={label} title={label} onClick={act}>
      <Icon size={13} aria-hidden="true" /> {text}
    </button>
  );
  const tool = (label: string, title: string, active: boolean, Icon: typeof Bold, act: () => unknown) => (
    <button type="button" className="ghost icon" aria-label={label} title={title} data-table={Icon === Table || undefined} aria-pressed={active} onClick={act}>
      <Icon size={16} aria-hidden="true" />
    </button>
  );
  return (
    // Pressing a tool must not take the cursor out of the text.
    <>
    <span ref={row} className="tools-row" role="group" aria-label={T.body.formatting} onMouseDown={(e) => e.preventDefault()}>
      {tool(T.body.bold, T.body.boldHow, on.bold, Bold, () => run().toggleBold().run())}
      {tool(T.body.italic, T.body.italicHow, on.italic, Italic, () => run().toggleItalic().run())}
      {tool(T.body.heading, T.body.headingHow, on.heading, Heading2, () => run().toggleHeading({ level: 2 }).run())}
      {tool(T.body.subheading, T.body.subheadingHow, on.subheading, Heading3, () => run().toggleHeading({ level: 3 }).run())}
      {tool(T.body.list, T.body.listHow, on.list, List, () => run().toggleBulletList().run())}
      {tool(T.body.quote, T.body.quoteHow, on.quote, Quote, () => run().toggleBlockquote().run())}
      {tool(T.body.table, T.body.table, on.table, Table, () => !on.table && setSizing((s) => (s ? null : row.current!.querySelector("[data-table]")!.getBoundingClientRect())))}
      {sizing && (
        <SizeGrid
          rect={sizing}
          onClose={(refocus) => {
            setSizing(null);
            if (refocus) editor.commands.focus();
          }}
          onPick={(cols, rows) => {
            setSizing(null);
            // After the text the cursor is in, so that nothing selected is replaced.
            run().setTextSelection(editor.state.selection.$to.end()).insertTable({ rows, cols, withHeaderRow: true }).run();
          }}
        />
      )}
      <button type="button" className="ghost link-tool" title={T.body.linkHow} onClick={onLink}>
        <Link2 size={16} aria-hidden="true" /> {T.body.link}
      </button>
    </span>
    {on.table && (
      <span className="table-row" role="group" aria-label={T.body.table} onMouseDown={(e) => e.preventDefault()}>
        <span>
          <small>{T.body.row}</small>
          {small(T.body.rowAbove, T.body.above, Plus, () => run().addRowBefore().run())}
          {small(T.body.rowBelow, T.body.below, Plus, () => run().addRowAfter().run())}
          {small(T.body.rowRemove, T.body.remove, Trash2, () => removeFromTable(editor, "deleteRow"))}
        </span>
        <span>
          <small>{T.body.column}</small>
          {small(T.body.columnLeft, T.body.left, Plus, () => run().addColumnBefore().run())}
          {small(T.body.columnRight, T.body.right, Plus, () => run().addColumnAfter().run())}
          {small(T.body.columnRemove, T.body.remove, Trash2, () => removeFromTable(editor, "deleteColumn"))}
        </span>
        {small(T.body.tableDelete, T.body.table, Trash2, () => run().deleteTable().run())}
      </span>
    )}
    </>
  );
}

const [COLUMNS, ROWS] = [8, 8];

/** Picks a new table's size by pointing at its last cell, or with the arrow keys. */
function SizeGrid({ rect, onPick, onClose }: { rect: Rect; onPick: (columns: number, rows: number) => void; onClose: (refocus: boolean) => void }) {
  const [[columns, rows], setSize] = useState([2, 3]);
  const at = useRef<HTMLButtonElement>(null);
  useEffect(() => at.current?.focus(), [columns, rows]);
  const move = (e: { key: string; preventDefault: () => void }) => {
    const [dx, dy] = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, number[]>)[e.key] ?? [0, 0];
    if (!dx && !dy) return;
    e.preventDefault();
    setSize(([c, r]) => [Math.min(COLUMNS, Math.max(1, c + dx)), Math.min(ROWS, Math.max(1, r + dy))]);
  };
  return (
    <Popup rect={rect} onClose={() => onClose(true)} className="size-grid">
      <div role="group" aria-label={T.body.tableSize} onKeyDown={move} onBlur={(e) => !e.currentTarget.contains(e.relatedTarget) && onClose(false)}>
        {Array.from({ length: COLUMNS * ROWS }, (_, i) => {
          const [c, r] = [(i % COLUMNS) + 1, Math.floor(i / COLUMNS) + 1];
          const last = c === columns && r === rows;
          return (
            <button
              key={i}
              type="button"
              ref={last ? at : undefined}
              tabIndex={last ? 0 : -1}
              aria-label={T.body.size(c, r)}
              className={c <= columns && r <= rows ? "in" : undefined}
              onMouseEnter={() => setSize([c, r])}
              onClick={() => onPick(c, r)}
            />
          );
        })}
      </div>
      <p>{T.body.size(columns, rows)}</p>
    </Popup>
  );
}

/** A small panel beside the text; it closes when the page scrolls under it. */
function Popup({ rect, onClose, className, children }: { rect: Rect; onClose: (esc: boolean) => void; className: string; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  // Lifted above the page: the glass of a panel would else be what "fixed" is measured from. Set here and not as an
  // attribute, which would hide it while its field takes the focus.
  useLayoutEffect(() => {
    const at = ref.current!;
    if (!at.showPopover) return;
    at.popover = "manual";
    at.showPopover();
  }, []);
  useEffect(() => {
    const scrolled = (e: Event) => !ref.current?.contains(e.target as globalThis.Node) && close.current(false);
    window.addEventListener("scroll", scrolled, true);
    return () => window.removeEventListener("scroll", scrolled, true);
  }, []);
  const below = rect.bottom + 300 < window.innerHeight || rect.top < 300;
  return (
    <div
      ref={ref}
      className={`popup ${className}`}
      style={{ left: Math.max(8, Math.min(rect.left, window.innerWidth - 350)), ...(below ? { top: rect.bottom + 6 } : { bottom: window.innerHeight - rect.top + 6 }) }}
      onKeyDown={(e) => e.key === "Escape" && onClose(true)}
    >
      {children}
    </div>
  );
}

/** Finds an entry to link to: for text typed after `[[` or `@`, or in its own box for the Link button. */
function Finder({ finding, timeline, keys, onPick, onClose }: { finding: Finding; timeline: string; keys: RefObject<((e: KeyboardEvent) => boolean) | null>; onPick: (t: LinkTarget) => void; onClose: () => void }) {
  const [own, setOwn] = useState(finding.query);
  const query = (finding.typed ? finding.query : own).trim();
  const [found, setFound] = useState<{ query: string; list: LinkTarget[] }>({ query: "", list: [] });
  const [hit, setHit] = useState(0);
  // Enter pressed before the answer came: the first match is taken when it does.
  const enter = useRef(false);
  const pickRef = useRef(onPick);
  pickRef.current = onPick;
  useEffect(() => {
    enter.current = false;
    if (!query) return setFound({ query, list: [] });
    let live = true;
    findEntries(timeline, query)
      .catch(() => [])
      .then((answer) => {
        const list = answer ?? [];
        if (!live) return;
        if (enter.current && list.length) return pickRef.current(list[0]);
        setFound({ query, list });
        setHit(0);
      });
    return () => {
      live = false;
    };
  }, [query, timeline]);
  const waiting = query !== found.query;
  const none = !!query && !waiting && !found.list.length;
  const onKey = (e: Pick<KeyboardEvent, "key" | "ctrlKey" | "shiftKey">): boolean => {
    if (e.key === "Escape") onClose();
    else if (!query || none || e.ctrlKey || e.shiftKey) return false;
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") setHit((h) => (h + (e.key === "ArrowDown" ? 1 : found.list.length - 1)) % (found.list.length || 1));
    else if (e.key !== "Enter" && e.key !== "Tab") return false;
    else if (waiting) enter.current = true;
    else onPick(found.list[hit]);
    return true;
  };
  useLayoutEffect(() => {
    if (!finding.typed) return;
    keys.current = onKey;
    return () => {
      keys.current = null;
    };
  });
  // An @ may just be an @: with no such entry it stays out of the way.
  if (none && finding.typed === "@") return null;
  return (
    <Popup rect={finding.rect} onClose={onClose} className="finder">
      {!finding.typed && (
        <input
          autoFocus
          aria-label={T.body.linkTo}
          autoComplete="off"
          placeholder={T.body.linkToHow}
          value={own}
          onChange={(e) => setOwn(e.target.value)}
          onKeyDown={(e) => {
            if (onKey(e)) {
              e.preventDefault();
              e.stopPropagation();
            }
          }}
        />
      )}
      <ul role="listbox" aria-label={T.body.matches}>
        {found.list.map((t, i) => (
          <li
            key={t.id}
            role="option"
            aria-selected={i === hit}
            onMouseDown={(e) => {
              e.preventDefault();
              onPick(t);
            }}
          >
            <span className="entry-name">{nameOf(t)}</span>
            {t.aliases.filter((a) => a !== nameOf(t) && a.toLowerCase().includes(query.toLowerCase())).slice(0, 1).map((a) => (
              <span key={a} className="muted">{a}</span>
            ))}
            <small>{t.type_name}</small>
          </li>
        ))}
      </ul>
      <span className="sr-only" role="status">
        {found.list[hit] && T.body.match(nameOf(found.list[hit]), found.list[hit].type_name, hit + 1, found.list.length)}
      </span>
      <p>{none ? T.body.noMatch(query) : found.list.length ? T.body.matchKeys : T.body.matchHow}</p>
    </Popup>
  );
}

/** Without Alt+Left and Alt+Right, which go back and forward. */
const writingKeys = defaultKeymap.map((k) => (/^Alt-Arrow(Left|Right)$/.test(k.key ?? "") ? { ...k, key: undefined } : k));

/** The Markdown itself, in CodeMirror, with the same `[[` and `@` lookup. */
function SourceEditor({ value, editing, timeline, onChange, onBlur, pictures }: Props) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const text = useRef(value);
  const live = useRef({ onChange, onBlur, timeline });
  live.current = { onChange, onBlur, timeline };
  /** Where files go that are still being stored; the places move with the text. */
  const waits = useRef(new Set<{ at: number; left: number }>());
  const say = useRef(pictures.onSay);
  say.current = pictures.onSay;
  useEffect(() => {
    const complete = async (ctx: CompletionContext) => {
      const m = ctx.matchBefore(/(?:\[\[|(?<![^\s(“"'—-])@)[^[\]@\n]{0,60}/);
      const query = m?.text.replace(/^(\[\[|@)/, "").trim();
      if (!m || !query) return null;
      const found = (await findEntries(live.current.timeline, query).catch(() => [])) ?? [];
      if (ctx.aborted || !found.length) return null;
      const options = found.map((t) => ({ label: nameOf(t), detail: t.type_name, apply: `[${escapeLabel(linkText(t))}](${entityHref(t.id)})` }));
      return { from: m.from, filter: false, options };
    };
    const v = new EditorView({
      parent: host.current!,
      doc: text.current,
      extensions: [
        history(),
        keymap.of([...completionKeymap, ...writingKeys, ...historyKeymap]),
        EditorView.lineWrapping,
        EditorState.readOnly.of(!editing),
        EditorView.editable.of(editing),
        EditorView.contentAttributes.of({ "aria-label": T.body.bodySource, spellcheck: "true" }),
        autocompletion({ override: [complete] }),
        EditorView.updateListener.of((u) => {
          if (!u.docChanged) return;
          for (const w of waits.current) w.at = u.changes.mapPos(w.at, 1);
          const md = u.state.doc.toString();
          // CodeMirror counts lines, not line endings; the text keeps the kind it came with.
          const next = text.current.includes("\r\n") ? md.replace(/\n/g, "\r\n") : md;
          if (next === text.current) return;
          text.current = next;
          live.current.onChange(next);
        }),
        EditorView.domEventHandlers({ blur: () => live.current.onBlur() }),
      ],
    });
    view.current = v;
    return () => v.destroy();
  }, [editing]);
  useEffect(() => {
    const v = view.current;
    if (!v || value === text.current) return;
    text.current = value;
    const places = [...waits.current].map((w) => [w, w.at] as const);
    v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: value } });
    for (const [w, at] of places) w.at = Math.min(at, v.state.doc.length);
  }, [value]);
  /** Puts a picture's line before the paragraph (or list, or code) at `at`. */
  const place = (v: EditorView, sha: string, at: number) => {
    const changes = v.state.changes(lineBefore(v.state.doc.toString(), at, pictureMarkdown({ sha, alt: "", title: withLook("", FIRST) })));
    return { changes, selection: v.state.selection.map(changes, 1) };
  };
  useImperativeHandle(pictures.placing, () => ({
    hold: () => {},
    expect: (e, all) => {
      const v = view.current;
      if (!v || !editing || !host.current?.contains(e.target as globalThis.Node)) return undefined;
      const at = "dataTransfer" in e ? v.posAtCoords({ x: (e as DragEvent).clientX, y: (e as DragEvent).clientY }) : null;
      const mark = { at: at ?? v.state.selection.main.head, left: all.length };
      waits.current.add(mark);
      return (file, sha) => {
        if (!--mark.left) waits.current.delete(mark);
        if (!sha) return;
        if (host.current && view.current) view.current.dispatch(place(view.current, sha, mark.at));
        else say.current(T.placed.notPlaced(file.name));
      };
    },
    put: (sha) => {
      const v = view.current;
      if (v) v.dispatch({ ...place(v, sha, v.state.selection.main.head), scrollIntoView: true });
    },
    menu: () => [],
  }));
  return <div ref={host} className="body-source" />;
}
