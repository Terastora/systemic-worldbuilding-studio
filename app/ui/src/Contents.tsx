import type { Editor } from "@tiptap/react";
import { ChevronDown, ChevronRight, CornerDownRight, ListCollapse, ListTree, PanelLeftClose, PanelLeftOpen, TableOfContents } from "lucide-react";
import { type RefObject, useEffect, useImperativeHandle, useLayoutEffect, useRef, useState } from "react";
import { type Line, readLines } from "./headings";
import type { MenuItem } from "./pictures";
import { T } from "./texts";

/** Marks a line of the contents for the right-click menu. */
export const LINE = "contents:";
export type ContentsActions = {
  /** Goes to the list, opening it if need be. */
  go: () => void;
  /** What can be done with a line, by its key. */
  menu: (key: string) => MenuItem[][];
};
const TOP = "";
const STORE = "sws.contents";
/** The page's width from which the list has room beside the text. */
const ROOMY = 780;
/** Longer lists show the parts of the chapter being read only. */
const MANY = 12;
const icon = { size: 15, "aria-hidden": true } as const;

const same = (a: Line[], b: Line[]) => a.length === b.length && a.every((l, i) => l.key === b[i].key && l.depth === b[i].depth && l.el === b[i].el);
const within = (line: Line | undefined | null, key: string): boolean => !!line && (line.key === key || within(line.parent, key));

/** Moves the view and the focus (while writing, the cursor) to a heading or part. */
function jump(el: HTMLElement, toTop: boolean) {
  const behavior = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth";
  const doc = el.closest<HTMLElement & { editor?: Editor }>(".doc[contenteditable=true]");
  if (doc?.editor) doc.editor.chain().setTextSelection(doc.editor.view.posAtDOM(el, 0)).focus(undefined, { scrollIntoView: false }).run();
  else {
    if (!el.matches("input")) el.tabIndex = -1;
    // In the text it would be in the way of the cursor later.
    if (el.closest(".doc")) el.addEventListener("blur", () => el.removeAttribute("tabindex"), { once: true });
    el.focus({ preventScroll: true });
  }
  if (toTop) el.closest(".page")?.scrollTo?.({ top: 0, behavior });
  else el.scrollIntoView?.({ block: "start", behavior });
}

/**
 * The contents of an entry's page (`root` holds what they list, `id` is the page): a list beside the text where there
 * is room, otherwise a button that opens it. Both are null when there is too little to list.
 */
export function useContents(root: RefObject<HTMLElement | null>, id: string, actions?: RefObject<ContentsActions | null>) {
  const [{ lines, worth }, setRead] = useState<ReturnType<typeof readLines>>({ lines: [], worth: false });
  const [current, setCurrent] = useState(TOP);
  /** What the arrows said, over what is open by itself. */
  const [folds, setFolds] = useState<Record<string, boolean>>({});
  const [roomy, setRoomy] = useState(false);
  const [hidden, setHidden] = useState(() => localStorage.getItem(STORE) === "hidden");
  const [open, setOpen] = useState(false);
  const nav = useRef<HTMLElement>(null);
  const opener = useRef<HTMLButtonElement>(null);
  /** What had the focus before the list did. */
  const from = useRef<HTMLElement | null>(null);
  /** The line jumped to; it stays the current one until the author scrolls. */
  const pinned = useRef<string | null>(null);
  const beside = worth && roomy && !hidden;

  const locate = useRef(() => {});
  locate.current = () => {
    const page = root.current?.closest(".page");
    if (!page || pinned.current !== null) return;
    const limit = page.getBoundingClientRect().top + page.clientHeight / 4;
    setCurrent(lines.filter((l) => l.el.getBoundingClientRect().top <= limit).at(-1)?.key ?? TOP);
  };
  useLayoutEffect(() => {
    [pinned.current, from.current] = [null, null];
    setFolds({});
    setOpen(false);
  }, [id]);
  useLayoutEffect(() => {
    const at = root.current;
    const page = at?.closest<HTMLElement>(".page");
    if (!at || !page) return;
    const read = () => {
      const next = readLines(at);
      setRead((old) => (old.worth === next.worth && same(old.lines, next.lines) ? old : next));
    };
    const measure = () => setRoomy(page.offsetWidth >= ROOMY);
    let waiting = 0;
    const soon = (what: () => void) => () => {
      cancelAnimationFrame(waiting);
      waiting = requestAnimationFrame(what);
    };
    const scrolled = soon(() => locate.current());
    const free = () => (pinned.current = null);
    read();
    measure();
    const written = new MutationObserver(read);
    written.observe(at, { childList: true, subtree: true, characterData: true });
    const sized = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(() => (measure(), scrolled()));
    sized?.observe(page);
    // Pictures in the text change where its headings are.
    sized?.observe(at);
    page.addEventListener("scroll", scrolled);
    const byHand = ["wheel", "touchmove", "pointerdown", "keydown"];
    byHand.forEach((e) => window.addEventListener(e, free, true));
    return () => {
      cancelAnimationFrame(waiting);
      written.disconnect();
      sized?.disconnect();
      page.removeEventListener("scroll", scrolled);
      byHand.forEach((e) => window.removeEventListener(e, free, true));
    };
  }, [id]);
  useLayoutEffect(() => locate.current(), [lines]);

  const parents = new Set(lines.map((l) => l.parent?.key));
  const reading = lines.find((l) => l.key === current);
  const isOpen = (l: Line) => folds[l.key] ?? (lines.length <= MANY || within(reading, l.key));
  const isShown = (l: Line): boolean => !l.parent || (isOpen(l.parent) && isShown(l.parent));
  let marked = reading;
  while (marked && !isShown(marked)) marked = marked.parent ?? undefined;
  const mark = marked?.key ?? TOP;

  // The list's own scrolling follows the mark; the page must not move with it.
  const follow = () => {
    const [box, row] = [nav.current, nav.current?.querySelector<HTMLElement>("[aria-current]")];
    if (!box || !row) return;
    const [b, r] = [box.getBoundingClientRect(), row.getBoundingClientRect()];
    if (r.top < b.top + 40) box.scrollTop -= b.top + 40 - r.top;
    else if (r.bottom > b.bottom - 40) box.scrollTop += r.bottom - b.bottom + 40;
  };
  useEffect(follow, [mark, open, beside]);

  const focusList = () => {
    follow();
    nav.current?.querySelector<HTMLElement>("[aria-current]")?.focus({ preventScroll: true });
  };
  // Under its button, or in the window if that is out of sight: opened by keys far down, the page stays where it is.
  useLayoutEffect(() => {
    if (!open || !nav.current || !opener.current) return;
    const at = opener.current.parentElement!.parentElement!.getBoundingClientRect();
    const { height, width } = nav.current.getBoundingClientRect();
    nav.current.style.top = `${Math.max(100, Math.min(at.bottom + 8, window.innerHeight - height - 8))}px`;
    nav.current.style.left = `${Math.max(16, at.right - width)}px`;
    focusList();
  }, [open]);
  useEffect(() => {
    if (!open) return;
    const outside = (e: Event) => {
      const el = e.target as Element;
      if (!nav.current?.contains(el) && !opener.current?.contains(el) && !el.closest?.("[role=menu]")) setOpen(false);
    };
    window.addEventListener("pointerdown", outside);
    return () => window.removeEventListener("pointerdown", outside);
  }, [open]);

  const goTo = (key: string) => {
    const line = lines.find((l) => l.key === key);
    const el = line?.el ?? root.current?.closest("article")?.querySelector<HTMLElement>("h1, input.title");
    setOpen(false);
    if (!el) return;
    from.current = null;
    jump(el, !line);
    pinned.current = key;
    setCurrent(key);
  };
  const back = () => {
    setOpen(false);
    if (from.current?.isConnected) from.current.focus({ preventScroll: true });
    else root.current?.closest<HTMLElement>(".page")?.focus({ preventScroll: true });
  };
  const toggleList = () => {
    from.current = opener.current;
    setOpen(!open);
  };
  const keep = (at: "hidden" | "shown") => {
    localStorage.setItem(STORE, at);
    setHidden(at === "hidden");
    setOpen(false);
    // To what stands in place of the pressed button once it is there.
    requestAnimationFrame(() => (at === "hidden" ? opener.current?.focus() : focusList()));
  };
  const fold = (l: Line) => setFolds((f) => ({ ...f, [l.key]: !isOpen(l) }));
  const foldAll = (to: boolean) => setFolds(Object.fromEntries(lines.map((l) => [l.key, to])));
  useImperativeHandle<ContentsActions | null, ContentsActions | null>(actions, () =>
    worth
      ? {
          go: () => {
            const at = document.activeElement as HTMLElement | null;
            if (!nav.current?.contains(at)) from.current = at;
            if (beside || open) focusList();
            else setOpen(true);
          },
          menu: (key) => {
            const line = lines.find((l) => l.key === key);
            return [
              [
                { label: T.contents.goThere, icon: <CornerDownRight {...icon} />, run: () => goTo(key) },
                ...(line && parents.has(key) ? [{ label: isOpen(line) ? T.contents.fold : T.contents.unfold, icon: isOpen(line) ? <ChevronDown {...icon} /> : <ChevronRight {...icon} />, run: () => fold(line) }] : []),
                ...(parents.size > 1
                  ? [
                      { label: T.contents.foldAll, icon: <ListCollapse {...icon} />, run: () => foldAll(false) },
                      { label: T.contents.unfoldAll, icon: <ListTree {...icon} />, run: () => foldAll(true) },
                    ]
                  : []),
                ...(beside ? [{ label: T.contents.hide, icon: <PanelLeftClose {...icon} />, run: () => keep("hidden") }] : []),
                ...(!beside && roomy ? [{ label: T.contents.keep, icon: <PanelLeftOpen {...icon} />, run: () => keep("shown") }] : []),
              ],
            ];
          },
        }
      : null,
  );
  if (!worth) return { button: null, list: null };

  const row = (key: string, text: string, line?: Line) => (
    <div className="row">
      {line && parents.has(key) ? (
        <button type="button" className="fold" aria-expanded={isOpen(line)} aria-label={T.contents.under(text)} onClick={() => fold(line)}>
          {isOpen(line) ? <ChevronDown size={13} aria-hidden="true" /> : <ChevronRight size={13} aria-hidden="true" />}
        </button>
      ) : (
        <span className="fold" />
      )}
      <button type="button" className="go" data-picture={LINE + key} data-name={text} data-bare aria-current={key === mark ? "location" : undefined} title={text.length > 40 ? text : undefined} onClick={() => goTo(key)}>
        <span>{text}</span>
      </button>
    </div>
  );
  const under = (parent: Line | null) =>
    lines
      .filter((l) => l.parent === parent)
      .map((l, i, all) => (
        <li key={l.key} className={l.part && i > 0 && !all[i - 1].part ? "parts" : undefined}>
          {row(l.key, l.text, l)}
          {parents.has(l.key) && isOpen(l) && <ul>{under(l)}</ul>}
        </li>
      ));
  const list = (
    <nav
      ref={nav}
      className={`contents${beside ? " beside" : " popup"}`}
      aria-label={T.contents.heading}
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.stopPropagation();
        back();
      }}
      onBlur={(e) => {
        const to = e.relatedTarget as Element | null;
        if (open && to && to !== opener.current && !e.currentTarget.contains(to) && !to.closest("[role=menu]")) setOpen(false);
      }}
    >
      <header>
        <h2>{T.contents.heading}</h2>
        {beside && <button type="button" className="ghost" aria-label={T.contents.hide} onClick={() => keep("hidden")}>{T.contents.hideShort}</button>}
        {!beside && roomy && <button type="button" className="ghost" onClick={() => keep("shown")}>{T.contents.keep}</button>}
      </header>
      <ul className="lines">
        <li>{row(TOP, T.contents.top)}</li>
        {under(null)}
      </ul>
    </nav>
  );
  return {
    button: beside ? null : (
      <span className="contents-button">
        <button ref={opener} type="button" aria-expanded={open} onClick={toggleList}>
          <TableOfContents size={14} aria-hidden="true" /> {T.contents.heading}
        </button>
        {open && list}
      </span>
    ),
    list: beside ? list : null,
  };
}
