// Putting pictures into an article and moving them there: what the mouse, the keys, the menu and the bar all come down to.
import type { Editor } from "@tiptap/core";
import { closeHistory } from "@tiptap/pm/history";
import { Fragment, type Node, Slice } from "@tiptap/pm/model";
import { type EditorState, NodeSelection, Plugin, PluginKey, TextSelection, type Transaction } from "@tiptap/pm/state";
import { isInTable } from "@tiptap/pm/tables";
import { Decoration, DecorationSet, type EditorView } from "@tiptap/pm/view";
import { LEAST, type Look, lookOf, MOST, shaOf, addressOf, type Side, withLook } from "./placed";

/** What a new picture gets: beside the text, with enough of both to see. */
export const FIRST: Look = { side: "right", width: 40 };
const STEP = 5;

/** What the pictures and files under the article and the page itself ask of the text being written. */
export type Placing = {
  /** Shows where the file held there would go; null: it is held elsewhere now. */
  hold: (e: DragEvent | null) => void;
  /** Whether what was dropped or pasted goes into the text. If so, what to call with each file once it is stored (null: it wasn't, or is no picture). */
  expect: (e: DragEvent | ClipboardEvent, files: File[]) => ((file: File, sha: string | null) => void) | undefined;
  /** Puts a picture before the paragraph the cursor is in. */
  put: (sha: string) => void;
  /** The actions for the picture that was right-clicked. */
  menu: () => import("./pictures").MenuItem[][];
};
/** A picture being dragged, from the text (`from`: where it is now) or from the pictures under it; `ratio`: its width to its height. */
export type Held = { sha: string; ratio: number; from?: () => number | undefined };
export const held: { now: Held | null } = { now: null };

const pictureAt = (state: EditorState, pos: number | undefined) => {
  const node = pos === undefined ? null : state.doc.nodeAt(pos);
  return node?.type.name === "picture" ? node : null;
};
/** Where the chosen picture is. */
export const chosen = ({ selection }: EditorState) => (selection instanceof NodeSelection && selection.node.type.name === "picture" ? selection.from : null);
const choose = (tr: Transaction, pos: number) => tr.setSelection(NodeSelection.create(tr.doc, pos)).scrollIntoView();
export const select = (view: EditorView, pos: number) => {
  if (pictureAt(view.state, pos) && chosen(view.state) !== pos) view.dispatch(view.state.tr.setSelection(NodeSelection.create(view.state.doc, pos)));
};

/** `apart`: a step of its own for undo, however soon after the last. */
function change(view: EditorView, pos: number, attrs: Partial<{ alt: string; title: string }>, apart = true) {
  const node = pictureAt(view.state, pos);
  if (!node || node.hasMarkup(node.type, { ...node.attrs, ...attrs })) return;
  const tr = view.state.tr.setNodeMarkup(pos, null, { ...node.attrs, ...attrs });
  view.dispatch((apart ? closeHistory(tr) : tr).setSelection(NodeSelection.create(tr.doc, pos)));
}
/** Before a caption is written: what is written now is no part of the change before. */
export const startCaption = (view: EditorView, pos: number) => {
  select(view, pos);
  view.dispatch(closeHistory(view.state.tr));
};
export const setCaption = (view: EditorView, pos: number, alt: string) => change(view, pos, { alt }, false);
/** Answers with how it looks then. A new width of a full one means that it is no longer full. */
export function setLook(view: EditorView, pos: number, look: Partial<Look>): Look | null {
  const node = pictureAt(view.state, pos);
  if (!node) return null;
  const now = lookOf(node.attrs.title);
  const side = look.side ?? (look.width !== undefined && look.width !== now.width && now.side === "full" ? "middle" : undefined);
  const title = withLook(node.attrs.title, { ...look, side });
  change(view, pos, { title }, look.width === undefined);
  return lookOf(title);
}
export const grow = (view: EditorView, pos: number, by: 1 | -1) => {
  const node = pictureAt(view.state, pos);
  const width = node && lookOf(node.attrs.title).width + by * STEP;
  return width === null ? null : setLook(view, pos, { width: Math.min(MOST, Math.max(LEAST, width)) });
};
const ROW: Side[] = ["left", "middle", "right"];
/** To the next side; a full one counts as in the middle. */
export const nextSide = (view: EditorView, pos: number, by: 1 | -1) => {
  const node = pictureAt(view.state, pos);
  const side = node && lookOf(node.attrs.title).side;
  return side && setLook(view, pos, { side: ROW[Math.min(2, Math.max(0, (side === "full" ? 1 : ROW.indexOf(side)) + by))] });
};

/** Takes the picture at `pos` to `to`, a place between the article's parts. */
export function move(view: EditorView, pos: number, to: number, side?: Side) {
  const node = pictureAt(view.state, pos);
  if (!node) return;
  // The same node, unless its side changes: then its Markdown stays as it was written (see `save` in markdown.ts).
  const title = side ? withLook(node.attrs.title, { side }) : node.attrs.title;
  if (to === pos || to === pos + node.nodeSize) return change(view, pos, { title });
  const tr = closeHistory(view.state.tr.delete(pos, pos + node.nodeSize));
  const at = tr.mapping.map(to);
  tr.insert(at, title === node.attrs.title ? node : node.type.create({ ...node.attrs, title }));
  view.dispatch(choose(tr, at));
}
const blank = (node: Node | null) => node?.type.name === "paragraph" && !node.content.size;
/** Past the paragraph (or whatever stands there) before or after it. Answers whether there was one. */
export function shift(view: EditorView, pos: number, by: 1 | -1): boolean {
  const { doc } = view.state;
  const at = doc.resolve(pos).index(0);
  const past = doc.maybeChild(at + by);
  // The empty line the editor keeps at the end is nothing to go past.
  if (!pictureAt(view.state, pos) || !past || (blank(past) && at + by === doc.childCount - 1)) return false;
  move(view, pos, by < 0 ? pos - past.nodeSize : pos + 1 + past.nodeSize);
  return true;
}
export function takeOut(view: EditorView, pos: number) {
  if (pictureAt(view.state, pos)) view.dispatch(closeHistory(view.state.tr.delete(pos, pos + 1)).scrollIntoView());
}
export function insert(view: EditorView, sha: string, pos: number, look: Look) {
  if (shaOf(addressOf(sha))) view.dispatch(choose(closeHistory(view.state.tr.insert(pos, pictureOf(view, sha, look))), pos));
}
const pictureOf = (view: EditorView, sha: string, look: Look) => view.state.schema.nodes.picture.create({ sha, title: withLook("", look) });
/** The place before the part of the article that the cursor is in; below a chosen picture, so that the next one follows it. */
export const atCursor = (state: EditorState) => {
  const { $from, to } = state.selection;
  return chosen(state) !== null ? to : $from.depth ? $from.before(1) : $from.pos;
};
/** Goes on writing in a new paragraph below the picture at `pos`. */
function below(view: EditorView, pos: number, text?: string) {
  const { schema, tr } = view.state;
  tr.insert(pos + 1, schema.nodes.paragraph.create(null, text ? schema.text(text) : null));
  view.dispatch(tr.setSelection(TextSelection.create(tr.doc, pos + 2 + (text?.length ?? 0))).scrollIntoView());
}
/** A table's cells can't hold the pictures of what is pasted into them: they go after the table. Answers with the rest, if there were any. */
export function afterTable(view: EditorView, slice: Slice): Slice | null {
  const { state } = view;
  const [pictures, rest]: Node[][] = [[], []];
  slice.content.forEach((n) => void (n.type.name === "picture" ? pictures : rest).push(n));
  if (!pictures.length || !isInTable(state)) return null;
  view.dispatch(state.tr.insert(state.selection.$from.after(1), pictures));
  return new Slice(Fragment.from(rest), slice.openStart, slice.openEnd);
}

export type Spot = Look & { pos: number; /** Where on the screen the line goes. */ y: number };
/** Where a picture let go at this point of the screen lands: between which parts of the article, and on which side. */
export function spotAt(view: EditorView, x: number, y: number, was: Look | null, from?: number): Spot {
  const column = view.dom.getBoundingClientRect();
  const third = Math.min(2, Math.max(0, Math.floor(((x - column.left) / (column.width || 1)) * 3)));
  const side = third === 1 && was?.side === "full" ? "full" : ROW[third];
  const look = { side, width: side === "full" ? MOST : was && was.side !== "full" ? was.width : lookOf(withLook("", { side })).width };
  const { doc } = view.state;
  const parts: { pos: number; box: DOMRect; picture: boolean }[] = [];
  doc.forEach((node, pos, i) => {
    if (blank(node) && i > 0 && i === doc.childCount - 1) return;
    const dom = view.nodeDOM(pos) as HTMLElement | null;
    const picture = node.type.name === "picture";
    // What holds a picture beside the text has no height itself.
    const box = (picture ? dom?.querySelector(".placed") : dom)?.getBoundingClientRect();
    if (box) parts.push({ pos, box, picture });
  });
  const over = parts.find(({ picture, pos, box }) => picture && pos !== from && x >= box.left && x <= box.right && y >= box.top && y <= box.bottom);
  if (over) return y < (over.box.top + over.box.bottom) / 2 ? { ...look, pos: over.pos, y: over.box.top } : { ...look, pos: over.pos + 1, y: over.box.bottom };
  const texts = parts.filter((p) => !p.picture);
  const next = texts.find(({ box }) => y < (box.top + box.bottom) / 2);
  if (next) return { ...look, pos: next.pos, y: next.box.top };
  const last = parts.at(-1);
  return { ...look, pos: last ? last.pos + doc.nodeAt(last.pos)!.nodeSize : 0, y: last ? Math.max(...parts.map((p) => p.box.bottom)) : column.top };
}

type Mark = { id: number; pos: number; text: string };
const waiting = new PluginKey<Mark[]>("pictures-waiting");
let ids = 0;
/** Marks the place of a file that is still being stored; it stays between the same paragraphs whatever is written meanwhile. */
export function waitAt(view: EditorView, pos: number, text: string): number {
  view.dispatch(view.state.tr.setMeta(waiting, { id: ++ids, pos, text } satisfies Mark));
  return ids;
}
/** Takes the mark away and puts the picture there, if there is one. The author may be writing: the cursor and the page stay where they are. */
export function arrived(view: EditorView, id: number, sha: string | null, look: Look) {
  const mark = waiting.getState(view.state)?.find((m) => m.id === id);
  if (!mark) return;
  const tr = view.state.tr.setMeta(waiting, { gone: id });
  view.dispatch(sha && shaOf(addressOf(sha)) ? closeHistory(tr.insert(mark.pos, pictureOf(view, sha, look))) : tr);
}
/** The nearest place between the article's parts. */
function between(doc: Node, pos: number): number {
  const $pos = doc.resolve(pos);
  if (!$pos.depth) return pos;
  const [before, after] = [$pos.before(1), $pos.after(1)];
  return pos - before <= after - pos ? before : after;
}

/** `told`: what the keys did. `pasted`: a picture that came with pasted text. */
export const placingPlugin = (does: { told?: (look: Look) => void; moved?: (up: boolean) => void; pasted?: (sha: string) => void }) =>
  new Plugin<Mark[]>({
    key: waiting,
    state: {
      init: () => [],
      apply(tr, marks, { doc }) {
        const meta = tr.getMeta(waiting) as Mark | { gone: number } | undefined;
        const gone = meta && "gone" in meta ? meta.gone : null;
        const moved = (m: Mark) => {
          // The whole text was read again: the same number of parts stays above.
          if (tr.getMeta("preventUpdate")) return tr.doc.resolve(0).posAtIndex(Math.min(doc.resolve(m.pos).index(0), tr.doc.childCount));
          // A picture that arrives goes before those that were asked for after it.
          return between(tr.doc, tr.mapping.map(m.pos, gone !== null && m.id > gone ? 1 : -1));
        };
        const now = tr.docChanged ? marks.map((m) => ({ ...m, pos: moved(m) })) : marks;
        if (gone !== null) return now.filter((m) => m.id !== gone);
        return meta ? [...now, meta as Mark] : now;
      },
    },
    props: {
      decorations(state) {
        const line = (text: string) => () => Object.assign(document.createElement("div"), { className: "placed-coming", textContent: text });
        return DecorationSet.create(state.doc, waiting.getState(state)!.map((m) => Decoration.widget(m.pos, line(m.text), { key: `waiting-${m.id}`, side: 1 })));
      },
      transformPasted(slice) {
        slice.content.descendants((n) => void (n.type.name === "picture" && does.pasted?.(n.attrs.sha)));
        return slice;
      },
      handleKeyDown(view, e) {
        const at = chosen(view.state);
        if (at === null || e.ctrlKey || e.metaKey) return false;
        if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
          const frame = (view.nodeDOM(at) as HTMLElement).querySelector(".placed")!;
          frame.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
          return true;
        }
        const arrow = { ArrowUp: -1, ArrowDown: 1, ArrowLeft: -1, ArrowRight: 1 }[e.key] as 1 | -1 | undefined;
        if (e.altKey) {
          if (!arrow) return false;
          if (e.key === "ArrowUp" || e.key === "ArrowDown") shift(view, at, arrow) && does.moved?.(arrow < 0);
          else does.told?.(nextSide(view, at, arrow)!);
          return true;
        }
        if (e.key === "Enter") {
          below(view, at);
          return true;
        }
        const by = ({ "+": 1, "=": 1, "-": -1, "−": -1 } as const)[e.key as "+"];
        if (!by) return false;
        does.told?.(grow(view, at, by)!);
        return true;
      },
      // Typing goes on below the picture; ProseMirror would put the text in its place.
      handleTextInput(view, from, _, text) {
        if (chosen(view.state) === null) return false;
        below(view, from, text);
        return true;
      },
    },
  });
