import type { Editor } from "@tiptap/core";
import { type ReactNodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from "@tiptap/react";
import { AlignHorizontalJustifyCenter, AlignHorizontalJustifyEnd, AlignHorizontalJustifyStart, Captions, ImageMinus, Minus, MoveDown, MoveUp, Plus, StretchHorizontal } from "lucide-react";
import { createContext, type CSSProperties, type DragEvent as ReactDragEvent, type MouseEvent as ReactMouseEvent, type PointerEvent as ReactPointerEvent, type ReactNode, type RefObject, useContext, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState } from "react";
import { type Attachment, assetData } from "./api";
import { DRAWN, type FileActions } from "./Attachments";
import { decoded } from "./drawing";
import { escapeLabel } from "./markdown";
import { captionOf, framed, LEAST, type Look, lookOf, MOST, Picture, SIDES, type Side } from "./placed";
import type { MenuItem } from "./pictures";
import { arrived, atCursor, FIRST, grow, held, insert, move, type Placing, placingPlugin, select, setCaption, setLook, shift, type Spot, spotAt, startCaption, takeOut, waitAt } from "./placing";
import Print from "./Print";
import { T } from "./texts";

/** The owner of a picture in the text for the right-click menu; `Placing.menu` knows which one it was. */
export const PLACED = "placed";
/** What an article needs to know of its entry's pictures. */
export type Pictures = {
  list: Attachment[];
  placing: RefObject<Placing | null>;
  files: RefObject<FileActions | null>;
  /** Not in the archive. */
  open: boolean;
  onEdit: () => void;
  /** Adds a stored picture to the entry. */
  onKeep: (sha: string) => void;
  onSay: (text: string) => void;
};
type Shared = Pick<Pictures, "list" | "open" | "files" | "onKeep"> & { editing: boolean; tell: (text: string) => void };
const Around = createContext<Shared | null>(null);
/** The one a menu was opened on. */
let asked: (() => number | undefined) | null = null;

const icon = { size: 15, "aria-hidden": true } as const;
const ICONS = { left: AlignHorizontalJustifyStart, middle: AlignHorizontalJustifyCenter, right: AlignHorizontalJustifyEnd, full: StretchHorizontal };
const lookText = ({ side, width }: Look) => (side === "full" ? T.placed.sides[side] : T.placed.look(T.placed.sides[side], width));

/** Width to height of a stored picture, looked up in the file if the entry doesn't have it; null: it isn't stored any more. */
export function useRatio(sha: string, kept: Attachment | undefined): number | null | undefined {
  const [found, setFound] = useState<number | null>();
  const known = !!kept?.width;
  useEffect(() => {
    if (known) return;
    let live = true;
    setFound(undefined);
    let there = false;
    decoded(
      () => assetData(sha).then((bytes) => ((there = true), bytes)),
      () => live,
      async (image) => setFound(image.width / image.height),
    ).catch(() => live && setFound(there ? 4 / 3 : null));
    return () => void (live = false);
  }, [sha, known]);
  return kept?.width ? kept.width / kept.height : found;
}

/** The picture itself in a frame of its shape, or a word that it is gone. */
function Plate({ sha, ratio, children }: { sha: string; ratio: number | null | undefined; children?: ReactNode }) {
  if (ratio === null) return <span className="placed-gone">{T.placed.gone}</span>;
  return (
    <span className="plate" style={{ "--r": ratio ?? 4 / 3 } as CSSProperties}>
      {ratio && <Print sha={sha} />}
      {children}
    </span>
  );
}
/** A picture in an earlier text, only to look at. */
export const PastPicture = ({ sha }: { sha: string }) => <Plate sha={sha} ratio={useRatio(sha, undefined)} />;

function PictureInText({ editor, node, selected, getPos, view }: ReactNodeViewProps) {
  const { list, editing, open, files, onKeep, tell } = useContext(Around)!;
  const { sha, alt, title } = node.attrs as { sha: string; alt: string; title: string };
  const kept = list.find((a) => a.sha256 === sha);
  const ratio = useRatio(sha, kept);
  /** The width while its edge is being dragged. */
  const [live, setLive] = useState<number | null>(null);
  const box = useRef<HTMLElement>(null);
  const words = useRef<HTMLTextAreaElement>(null);
  const barShown = editing && selected && live === null;
  const bar = useRef<HTMLSpanElement>(null);
  /** The bar stands over the picture; under it where the editor's tools or the window's edge are in the way. */
  const [under, setUnder] = useState(false);
  useLayoutEffect(() => {
    const page = box.current?.closest(".page");
    if (!barShown || !page) return;
    const measure = () => {
      const edge = page.querySelector(".editor-bar")?.getBoundingClientRect().bottom ?? page.getBoundingClientRect().top;
      setUnder(box.current!.getBoundingClientRect().top - bar.current!.offsetHeight - 8 < edge);
    };
    measure();
    page.addEventListener("scroll", measure);
    return () => page.removeEventListener("scroll", measure);
  }, [barShown]);
  const look = lookOf(title);
  const shown: Look = live === null ? look : { side: look.side === "full" ? "middle" : look.side, width: live };
  const own = captionOf(alt);
  const caption = own || kept?.caption || "";
  const name = caption || kept?.name || T.placed.picture;
  const { className, width } = framed(shown);
  const at = () => getPos() ?? -1;
  const does = (act: () => Look | null | "" | undefined) => () => {
    const now = act();
    if (now) tell(lookText(now));
  };
  const drag = (e: ReactDragEvent) => {
    e.stopPropagation();
    e.dataTransfer.setData(PLACED, sha);
    e.dataTransfer.effectAllowed = "move";
    select(view, at());
    held.now = { sha, ratio: ratio || 4 / 3, from: getPos };
  };
  /** Drags an edge: `way` is where outwards is. One in the middle grows on both sides. */
  const pull = (way: 1 | -1) => (e: ReactPointerEvent<HTMLElement>) => {
    if (e.button) return;
    e.preventDefault();
    const edge = e.currentTarget;
    const column = box.current!.closest(".doc")!.clientWidth;
    const [from, start] = [e.clientX, look.width];
    const reach = look.side === "left" || look.side === "right" ? 1 : 2;
    let now = start;
    edge.setPointerCapture?.(e.pointerId);
    const follow = (m: PointerEvent) => setLive((now = Math.min(MOST, Math.max(LEAST, Math.round(start + (reach * way * (m.clientX - from) * 100) / column)))));
    const done = (m: Event) => {
      if (m instanceof KeyboardEvent && m.key !== "Escape") return;
      m.stopPropagation();
      edge.removeEventListener("pointermove", follow);
      for (const end of ["pointerup", "pointercancel"]) edge.removeEventListener(end, done);
      window.removeEventListener("keydown", done, true);
      setLive(null);
      view.focus();
      if (m.type === "pointerup" && now !== start) does(() => setLook(view, at(), { width: now }))();
    };
    edge.addEventListener("pointermove", follow);
    for (const end of ["pointerup", "pointercancel"]) edge.addEventListener(end, done);
    window.addEventListener("keydown", done, true);
  };
  const tool = (label: string, title: string, Icon: typeof Plus, act: () => void, on?: boolean) => (
    <button key={label} type="button" className="ghost icon" aria-label={label} title={title} aria-pressed={on} onClick={act}>
      <Icon size={16} aria-hidden="true" />
    </button>
  );
  return (
    <NodeViewWrapper
      as="figure"
      ref={box}
      className={`${className}${selected && editing ? " chosen" : ""}${live === null ? "" : " sizing"}`}
      style={{ "--w": width } as CSSProperties}
      {...(editing ? { role: "group", "aria-label": `${name}, ${lookText(shown)}` } : {})}
      data-picture={PLACED}
      data-name={name}
      data-bare
      onMouseDown={(e: ReactMouseEvent) => {
        if (!editing || (e.target as Element).closest("textarea, button")) return;
        select(view, at());
        view.focus();
      }}
      onContextMenu={() => {
        asked = getPos;
        if (editing) select(view, at());
      }}
    >
      {editing ? (
        <div className="frame">
          <div className="hold" draggable onDragStart={drag} onDragEnd={() => (held.now = null)} onDoubleClick={() => ratio !== null && files.current?.view?.(sha, own)}>
            <Plate sha={sha} ratio={ratio} />
          </div>
          {ratio !== null && look.side !== "left" && <span className="grip before" onPointerDown={pull(-1)} />}
          {ratio !== null && look.side !== "right" && <span className="grip after" onPointerDown={pull(1)} />}
          {live !== null && <output className="percent">{live}%</output>}
        </div>
      ) : (
        <Plate sha={sha} ratio={ratio}>
          <button type="button" className="look" aria-label={T.files.viewNamed(name)} onClick={() => files.current?.view?.(sha, own)} />
        </Plate>
      )}
      {barShown && (
        <span ref={bar} className={`popup picture-bar${under ? " under" : ""}`} role="toolbar" aria-label={T.placed.bar} onMouseDown={(e) => e.preventDefault()} onKeyDown={(e) => e.key === "Escape" && view.focus()}>
          {SIDES.map((side) => tool(T.placed.sides[side], T.placed.sides[side], ICONS[side], does(() => setLook(view, at(), { side })), look.side === side))}
          {tool(T.placed.caption, T.placed.captionHow, Captions, () => words.current?.focus())}
          {tool(T.placed.takeOut, T.placed.takeOutHow, ImageMinus, () => (takeOut(view, at()), view.focus()))}
          <small>{look.width}%</small>
        </span>
      )}
      {editing ? (
        (selected || caption) && (
          <textarea
            ref={words}
            className="edit"
            rows={1}
            aria-label={T.placed.captionOf(name)}
            placeholder={kept?.caption || T.placed.caption}
            value={own}
            onFocus={() => startCaption(view, at())}
            onChange={(e) => setCaption(view, at(), escapeLabel(e.target.value.replace(/[\r\n]+/g, " ")))}
            onKeyDown={(e) => {
              const key = e.key.toLowerCase();
              // The text has one undo, for its captions too.
              if ((e.ctrlKey || e.metaKey) && (key === "z" || key === "y")) {
                e.preventDefault();
                return void (key === "y" || e.shiftKey ? editor.commands.redo() : editor.commands.undo());
              }
              if (key !== "escape" && key !== "enter") return;
              e.preventDefault();
              view.focus();
            }}
          />
        )
      ) : (
        caption && <figcaption>{caption}</figcaption>
      )}
      {editing && open && (ratio === null || !kept) && (
        <p className="placed-note">
          {ratio !== null && T.placed.removed}{" "}
          {ratio && (
            <button type="button" className="link" onClick={() => onKeep(sha)}>
              {T.placed.addAgain}
            </button>
          )}
          <button type="button" className="link" onClick={() => (takeOut(view, at()), view.focus())}>
            {T.placed.takeOut}
          </button>
        </p>
      )}
    </NodeViewWrapper>
  );
}

type Does = Parameters<typeof placingPlugin>[0];
/** The picture as the page shows it; `markdown.ts` has the same without one. */
export const ShownPicture = Picture.extend<object, Does>({
  addStorage: () => ({}),
  // The picture sees to its own presses: ProseMirror would cancel them, and with them the drag that they begin.
  addNodeView: () =>
    ReactNodeViewRenderer(PictureInText, {
      stopEvent: ({ event }) => (event.target as Element).matches("textarea") || !/^(copy|cut|paste|drop|dragenter|dragover)$/.test(event.type),
    }),
  addProseMirrorPlugins() {
    return [placingPlugin(this.storage)];
  },
});

/** Around the text: takes pictures that are dragged over it, and is what others ask to place one (`Placing`). */
export function PictureArea({ editor, editing, pictures, children }: { editor: Editor; editing: boolean; pictures: Pictures; children: ReactNode }) {
  const { list, open, placing, files, onEdit } = pictures;
  const area = useRef<HTMLDivElement>(null);
  const [spot, setSpot] = useState<(Spot & { ratio: number }) | null>(null);
  /** Said aloud: what just changed about a picture. */
  const [told, tell] = useState("");
  const { view } = editor;
  const now = useRef(pictures);
  now.current = pictures;
  const keep = (sha: string) => {
    if (!now.current.list.some((a) => a.sha256 === sha)) assetData(sha).then(() => now.current.onKeep(sha)).catch(() => now.current.onSay(T.placed.notHere));
  };
  // Every picture is drawn again when this changes, so not at each letter that is written.
  const shared = useMemo<Shared>(() => ({ list, open, files, editing, onKeep: keep, tell }), [list, open, files, editing]);
  Object.assign((editor.storage as unknown as { picture: Does }).picture, { told: (l: Look) => tell(lookText(l)), moved: (up: boolean) => tell(up ? T.placed.wentUp : T.placed.wentDown), pasted: keep } satisfies Does);

  const find = (e: { clientX: number; clientY: number }, what: Held | null): Spot => {
    const from = what?.from?.();
    const node = from === undefined ? null : view.state.doc.nodeAt(from);
    return spotAt(view, e.clientX, e.clientY, node && lookOf(node.attrs.title), from);
  };
  const inText = (e: Event) => editing && !!area.current?.contains(e.target as Node);
  // The picture that was dragged may be gone by the time the browser says that its drag ended.
  useEffect(() => {
    if (!spot) return;
    const over = () => setSpot(null);
    const events = ["dragend", "mousemove", "blur"];
    events.forEach((name) => window.addEventListener(name, over));
    return () => events.forEach((name) => window.removeEventListener(name, over));
  }, [!spot]);

  useImperativeHandle(placing, () => ({
    hold: (e) => setSpot(e && inText(e) ? { ...find(e, null), ratio: 4 / 3 } : null),
    expect: (e, all) => {
      setSpot(null);
      if (!inText(e)) return undefined;
      const drop = "dataTransfer" in e ? find(e as DragEvent, null) : { ...FIRST, pos: atCursor(view.state) };
      const marks = new Map(all.filter((f) => DRAWN.test(f.type)).map((f) => [f, waitAt(view, drop.pos, T.placed.coming(f.name))]));
      return (file, sha) => {
        const mark = marks.get(file);
        if (mark === undefined) return;
        if (area.current) arrived(view, mark, sha, drop);
        else if (sha) now.current.onSay(T.placed.notPlaced(file.name));
      };
    },
    put: (sha) => {
      insert(view, sha, atCursor(view.state), FIRST);
      view.focus();
      tell(lookText(FIRST));
    },
    menu: () => {
      const pos = asked?.();
      const node = pos === undefined ? null : view.state.doc.nodeAt(pos);
      if (pos === undefined || node?.type.name !== "picture") return [];
      const { sha, alt, title } = node.attrs;
      const look = lookOf(title);
      const own = files.current?.about?.(sha, captionOf(alt)) ?? [];
      if (!open) return [own];
      const index = view.state.doc.resolve(pos).index(0);
      const item = (label: string, Icon: typeof Plus, act: () => Look | null | "" | boolean | void, keys?: string, disabled?: boolean): MenuItem => ({
        label,
        keys,
        disabled,
        icon: <Icon {...icon} />,
        run: () => {
          onEdit();
          const now = act();
          if (now && typeof now === "object") tell(lookText(now));
        },
      });
      const side = (s: Side, keys?: string) => item(T.placed.sides[s], ICONS[s], () => setLook(view, pos, { side: s }), keys, look.side === s);
      return [
        own,
        [side("left", "Alt+←"), side("middle"), side("right", "Alt+→"), side("full")],
        [
          item(T.placed.larger, Plus, () => grow(view, pos, 1), "+", look.width === MOST),
          item(T.placed.smaller, Minus, () => grow(view, pos, -1), "−", look.width === LEAST),
          item(T.placed.up, MoveUp, () => shift(view, pos, -1), "Alt+↑", index === 0),
          item(T.placed.down, MoveDown, () => shift(view, pos, 1), "Alt+↓", index === view.state.doc.childCount - 1),
        ],
        [
          item(T.placed.editCaption, Captions, () => {
            select(view, pos);
            // Once the menu has given the focus back, and the box is there.
            setTimeout(() => (view.nodeDOM(pos) as HTMLElement | null)?.querySelector("textarea")?.focus());
          }),
          ...(list.some((a) => a.sha256 === sha) ? [] : [item(T.placed.addAgain, Plus, () => keep(sha))]),
          item(T.placed.takeOut, ImageMinus, () => takeOut(view, pos), "Delete"),
        ],
      ];
    },
  }));

  const over = (e: ReactDragEvent) => {
    if (!held.now || !editing) return;
    e.preventDefault();
    e.stopPropagation();
    const to = find(e, held.now);
    if (e.type !== "drop") {
      e.dataTransfer.dropEffect = "move";
      return setSpot({ ...to, ratio: held.now.ratio });
    }
    setSpot(null);
    const { sha, from } = held.now;
    held.now = null;
    const pos = from?.();
    if (from) pos !== undefined && move(view, pos, to.pos, to.side);
    else insert(view, sha, to.pos, to);
    view.focus();
    tell(lookText(to));
  };
  const top = spot && spot.y - area.current!.getBoundingClientRect().top;
  return (
    <Around value={shared}>
      <div ref={area} className="picture-area" onDragEnterCapture={over} onDragOverCapture={over} onDropCapture={over} onDragLeave={(e) => !e.currentTarget.contains(e.relatedTarget as Node | null) && setSpot(null)}>
        {children}
        {spot && (
          <div className="placed-spot" style={{ top: top! }} aria-hidden="true">
            <span className={framed(spot).className} style={{ "--w": `${spot.width}%`, aspectRatio: spot.ratio } as CSSProperties}>
              <b>{lookText(spot)}</b>
            </span>
          </div>
        )}
        <p aria-live="polite" className="sr-only">{told}</p>
      </div>
    </Around>
  );
}
type Held = NonNullable<typeof held.now>;
