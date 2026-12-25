import { Archive, ArrowUpRight, ChevronsDownUp, FileText, Folder as FolderIcon, FolderInput, FolderOpen, FolderOutput, FolderPlus, Inbox, ListTree, MoreHorizontal, Pencil, Plus, Trash2 } from "lucide-react";
import { type RefObject, useEffect, useImperativeHandle, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { changes, createFolder, deleteFolder, type EntrySummary, errorMessage, type Filing, filterFiled, type FiledMatches, type Folder, folderEntries, type Folders, listFolders, moveToFolder, renameFolder } from "./api";
import { type Command, Palette, type PaletteWords } from "./Commands";
import type { MenuItem, Target } from "./pictures";
import { ENTRY_DROPPED } from "./Relationships";
import { named } from "./shown";
import { Perhaps } from "./AsOf";
import { T } from "./texts";

/** What the right-click menu can do with the folders. */
export type FolderActions = {
  folder: (id: string) => MenuItem[][];
  entry: (id: string, name: string, folder: string) => MenuItem[];
  /** For a picked row among several: what can be done with all of them; null otherwise. */
  many: (id: string) => MenuItem[][] | null;
  newFolder: () => void;
};

/** A list's key: a folder's id, or this for the entries in none. */
const UNFILED = "";
const PAGE = 200;
/** Deeper than this, rows stop moving right, so that names keep their room. */
const INDENTS = 6;
const icon = { size: 15, "aria-hidden": true } as const;

/** What is being moved: entries, or one folder. */
type Move = { entries: string[]; folder?: string; name: string };
type Drag = { what: Move; over: string | null };
/** Where a drop takes a folder out of every folder; "" is "Not in a folder", for entries. */
const TOP = "top";
/** A name being typed: a folder's (`id`), or a new one's, which may then take something in. */
type Naming = { key: number; id?: string; parent: string | null; text: string; typed?: boolean; then?: Move; problem?: string };

type Props = {
  actions: RefObject<FolderActions | null>;
  visible: boolean;
  universe: string;
  timeline: string;
  /** Bumped by changes that don't go through `api.ts`'s count, such as a timeline reload. */
  revision: number;
  filter: string;
  active: string;
  types: { id: string; name: string }[];
  /** Something was changed: `at` is the count of writes that change left. */
  onFiled: (filing: Filing, text: string, at: number) => void;
  /** A write that was refused or changed nothing: the offer to undo from before it still holds. */
  onUnchanged: (at: number) => void;
  onError: (message: string | null) => void;
  /** Said in the toast, which outlasts a change of page. */
  onNotice: (message: string) => void;
  /** The sidebar is out of sight: a narrow window with the drawer shut. */
  away: boolean;
  onOpen: (e: { id: string; name: string }) => void;
  onNewEntry: (type: string, folder: string) => void;
  onShowByType: (entry: string) => void;
  onArchive: (entries: string[]) => void;
  onClearFilter: () => void;
};

/** The author's folders in the sidebar. Stays mounted while hidden, so that what is open stays open. */
export default function FolderTree(p: Props) {
  const done = useSyncExternalStore(changes.subscribe, () => (p.visible ? changes.done() : 0));
  const scope = `${p.universe}|${p.timeline}|`;
  const stamp = `${scope}${done}|${p.revision}`;
  const current = useRef(stamp);
  current.current = stamp;
  const needle = p.filter.trim();

  const [data, setData] = useState<{ stamp: string; value: Folders } | null>(null);
  const [lists, setLists] = useState<Record<string, { stamp: string; value: EntrySummary[] }>>({});
  const [found, setFound] = useState<{ stamp: string; text: string; value: FiledMatches } | null>(null);
  const [open, setOpen] = useState<string[]>([]);
  const [limits, setLimits] = useState<Record<string, number>>({});
  const [naming, setNaming] = useState<Naming | null>(null);
  const [palette, setPalette] = useState<{ words: PaletteWords; commands: Command[] } | null>(null);
  /** Rows to give the focus to, the first that exists, once what is shown is up to date. */
  const [focus, setFocus] = useState<string[] | null>(null);
  const tree = useRef<HTMLDivElement>(null);

  const asked = useRef(new Set<string>());
  /** Asks once per state of the world; an answer that comes after it changed is dropped. */
  const ask = <V,>(what: string, call: () => Promise<V>, keep: (value: V) => void) => {
    const key = `${stamp}|${what}`;
    if (asked.current.has(key)) return;
    asked.current.add(key);
    call()
      .then((value) => current.current === stamp && value && keep(value))
      .catch((err) => p.onError(errorMessage(err)))
      .finally(() => asked.current.delete(key));
  };
  // What another timeline showed is never shown here; what a change outdated stays until the answer is in.
  const all = data?.stamp.startsWith(scope) ? data.value.folders : [];
  const byId = new Map(all.map((f) => [f.id, f]));
  const childrenOf = new Map<string | null, Folder[]>();
  for (const f of all) childrenOf.set(f.parent_id, [...(childrenOf.get(f.parent_id) ?? []), f]);
  const under = (parent: string | null) => childrenOf.get(parent) ?? [];
  const path = (id: string | null): string[] => (id && byId.has(id) ? [...path(byId.get(id)!.parent_id), id] : []);
  const inside = (id: string): string[] => [id, ...under(id).flatMap((f) => inside(f.id))];
  const nameOf = (id: string | null) => (id ? (byId.get(id)?.name ?? "") : T.folders.unfiled);

  // The last answer stays while the next letter's is on its way.
  const hits = needle && found?.stamp.startsWith(scope) ? found.value : null;
  /** While filtering: the matches in each folder, and how many each folder holds with the ones inside. */
  const hitsIn = new Map<string, EntrySummary[]>();
  const hitCount = new Map<string, number>();
  for (const { entry, folder_id } of hits?.entries ?? []) {
    const key = folder_id ?? UNFILED;
    hitsIn.set(key, [...(hitsIn.get(key) ?? []), entry]);
    for (const id of folder_id ? path(folder_id) : [UNFILED]) hitCount.set(id, (hitCount.get(id) ?? 0) + 1);
  }
  const onPath = new Set(hits?.folders.flatMap(path));
  /** Whether a folder lists all it has: not filtering, or its own name or one above it was found. */
  const full = (id: string) => !needle || path(id).some((x) => hits?.folders.includes(x));
  const show = (id: string) => !needle || hitCount.has(id) || onPath.has(id) || full(id);
  const forced = (id: string) => !!needle && (hitCount.has(id) || (!hits?.folders.includes(id) && onPath.has(id)));
  const isOpen = (id: string) => forced(id) || open.includes(id);

  // What the filter holds open doesn't close, and what is remembered stays as it was.
  const toggle = (id: string) => !forced(id) && setOpen((o) => (o.includes(id) ? o.filter((x) => x !== id) : [...o, id]));
  const reveal = (ids: string[]) => setOpen((o) => [...new Set([...o, ...ids])]);
  const wanted = [...new Set([...open, ...all.map((f) => f.id).filter((id) => forced(id) && full(id))])];
  useEffect(() => {
    if (!p.visible) return;
    if (data?.stamp !== stamp) ask("folders", () => listFolders(p.timeline), (value) => setData({ stamp, value }));
    for (const key of wanted)
      if (lists[key]?.stamp !== stamp) ask(`list|${key}`, () => folderEntries(p.timeline, key || null), (value) => setLists((l) => ({ ...l, [key]: { stamp, value } })));
    if (needle && (found?.stamp !== stamp || found.text !== needle))
      ask(`find|${needle}`, () => filterFiled(p.timeline, needle), (value) => setFound({ stamp, text: needle, value }));
  }, [p.visible, stamp, JSON.stringify(wanted), needle, data, lists, found]);

  const listFor = (key: string) => {
    const matched = hitsIn.get(key);
    const loaded = lists[key]?.stamp.startsWith(scope) ? lists[key].value : undefined;
    // While filtering only the matches, unless the folder's own name was found; they stand in until it has loaded.
    return needle && forced(key) && !full(key) ? (matched ?? []) : (loaded ?? matched ?? []);
  };
  /** The entry rows on show: only these can be picked, so nothing is ever done to what can't be seen. */
  const visible = new Map<string, { name: string; folder: string }>();
  const see = (key: string) => {
    for (const e of listFor(key).slice(0, limits[key] ?? PAGE)) visible.set(e.id, { name: e.name, folder: key });
  };
  const walk = (parent: string | null) => {
    for (const f of under(parent))
      if (show(f.id) && isOpen(f.id)) {
        walk(f.id);
        see(f.id);
      }
  };
  walk(null);
  if (show(UNFILED) && isOpen(UNFILED)) see(UNFILED);

  /** The entries picked, and the row a range starts from; gone with the timeline they were picked in. */
  const [picking, setPicking] = useState<{ scope: string; ids: string[]; from?: string; opened?: boolean }>({ scope, ids: [] });
  const from = picking.scope === scope ? picking.from : undefined;
  const picked = picking.scope === scope ? picking.ids.filter((id) => visible.has(id)) : [];
  /** `opened`: `start` was plainly clicked open, and goes along with the first Ctrl+click. */
  const pick = (ids: string[], start = from, opened = false) => setPicking({ scope, ids, from: start, opened });
  const toggleEntry = (id: string) => {
    // The first one picked takes along the row last used, as a file manager does.
    const first = !picked.length && picking.opened && from?.startsWith("e:") && visible.has(from.slice(2)) && from !== `e:${id}` ? [from.slice(2)] : picked;
    pick(first.includes(id) ? first.filter((x) => x !== id) : [...first, id], `e:${id}`);
  };
  const rowsNow = () => [...(tree.current?.querySelectorAll<HTMLElement>("[data-row]") ?? [])];
  /** Picks the entries from one row to another, as they stand. */
  const range = (a: string, b: string) => {
    const keys = rowsNow().map((r) => r.dataset.row!);
    const [i, j] = [keys.indexOf(a), keys.indexOf(b)].sort((x, y) => x - y);
    pick(
      keys.slice(i < 0 ? j : i, j + 1).filter((k) => k.startsWith("e:")).map((k) => k.slice(2)),
      a,
    );
  };

  const [drag, setDrag] = useState<Drag | null>(null);
  // The name follows the pointer without the tree being drawn again.
  const chip = useRef<HTMLDivElement>(null);
  const pointer = useRef({ x: 0, y: 0 });
  /** The latest of what a drag under way asks about. */
  const live = useRef({ goes: (_: Move, __: string | null) => false as boolean, opens: (_: Move, __: string) => false as boolean, drop: (_: Move, __: string) => {}, reveal });
  live.current = {
    goes: (what, to) => {
      if (to === null) return false;
      if (what.folder) return to !== UNFILED && !inside(what.folder).includes(to) && (byId.get(what.folder)?.parent_id ?? TOP) !== to;
      return to !== TOP && what.entries.some((id) => folderOf(id) !== to);
    },
    opens: (what, id) => byId.has(id) && !isOpen(id) && !(what.folder && inside(what.folder).includes(id)),
    drop: (what, to) => move(needing(what, to === TOP ? null : to || null), to === TOP ? null : to || null),
    reveal,
  };
  /** The folder a drop here would go to: the one the pointer is on or inside, else the top. */
  const targetAt = (el: Element | null) => {
    if (!el || !tree.current?.contains(el)) return null;
    const line = el.closest<HTMLElement>("[data-drop]");
    if (line) return line.dataset.drop!;
    return el.closest(".naming") ? null : TOP;
  };
  const stopDrag = useRef<() => void>(undefined);
  useEffect(() => () => stopDrag.current?.(), [scope, p.visible]);

  /** A press on a row may become a drag: by the mouse only, a finger scrolls and has "Move to folder…". */
  const press = (e: React.PointerEvent) => {
    if (e.button !== 0 || (e.pointerType && e.pointerType !== "mouse") || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const key = (e.target as Element).closest<HTMLElement>("[data-row]")?.dataset.row;
    if (!key || key === "u:") return;
    const id = key.slice(2);
    const together = key.startsWith("e:") && picked.includes(id);
    const what: Move = key.startsWith("f:") ? { entries: [], folder: id, name: byId.get(id)!.name } : several(together ? picked : [id]);
    const start = { x: e.clientX, y: e.clientY };
    const at = pointer.current;
    Object.assign(at, start);
    let drawn: string | null | undefined;
    let dragging = false;
    let hovered: string | null = null;
    let opening: ReturnType<typeof setTimeout> | undefined;
    let speed = 0;
    let scrolling: ReturnType<typeof setInterval> | undefined;

    const point = (el: Element | null) => {
      const to = targetAt(el);
      if (to !== hovered) {
        hovered = to;
        clearTimeout(opening);
        if (to && live.current.opens(what, to)) opening = setTimeout(() => live.current.reveal([to]), 600);
      }
      if (chip.current) Object.assign(chip.current.style, { left: `${at.x + 14}px`, top: `${at.y + 10}px` });
      const over = live.current.goes(what, to) ? to : null;
      if (over === drawn) return;
      drawn = over;
      setDrag({ what, over });
    };
    /** The click that follows letting go is not one. */
    const eatClick = () => {
      const eat = (click: Event) => (click.stopPropagation(), click.preventDefault());
      window.addEventListener("click", eat, true);
      setTimeout(() => window.removeEventListener("click", eat, true));
    };
    const move = (m: PointerEvent) => {
      if (!m.buttons) return stop(); // let go outside the window
      Object.assign(at, { x: m.clientX, y: m.clientY });
      if (!dragging) {
        if (Math.hypot(at.x - start.x, at.y - start.y) < 5) return;
        dragging = true;
        document.documentElement.classList.add("dragging");
        if (together) setPicking((s) => ({ ...s, opened: false }));
        else pick([], key);
        const list = tree.current?.closest<HTMLElement>(".sidebar");
        scrolling = setInterval(() => {
          if (!speed || !list) return;
          list.scrollTop += speed * 8;
          const below = document.elementFromPoint?.(at.x, at.y);
          if (below) point(below);
        }, 30);
      }
      const box = tree.current?.closest(".sidebar")?.getBoundingClientRect();
      speed = !box ? 0 : at.y < box.top + 40 ? -1 : at.y > box.bottom - 40 ? 1 : 0;
      point(m.target as Element);
    };
    const up = (u: PointerEvent) => {
      stop();
      if (!dragging) return;
      eatClick();
      const to = targetAt(u.target as Element);
      if (what.entries.length === 1 && (u.target as Element).closest(".rels")) window.dispatchEvent(new CustomEvent(ENTRY_DROPPED, { detail: { id: what.entries[0], name: what.name } }));
      if (live.current.goes(what, to)) live.current.drop(what, to!);
    };
    /** Gives the drag up while the button is still down: letting go is no click then. */
    const cancel = () => {
      stop();
      if (!dragging) return;
      const over = () => {
        window.removeEventListener("pointerup", released, true);
        window.removeEventListener("pointerdown", over, true);
      };
      const released = () => (over(), eatClick());
      window.addEventListener("pointerup", released, true);
      // Let go where no pointerup is heard: the next press ends the waiting.
      window.addEventListener("pointerdown", over, true);
    };
    const escape = (k: KeyboardEvent) => {
      if (k.key !== "Escape" || !dragging) return;
      k.preventDefault();
      k.stopPropagation();
      cancel();
    };
    const stop = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", stop);
      window.removeEventListener("blur", stop);
      window.removeEventListener("contextmenu", cancel, true);
      window.removeEventListener("keydown", escape, true);
      clearTimeout(opening);
      clearInterval(scrolling);
      document.documentElement.classList.remove("dragging");
      setDrag(null);
    };
    stopDrag.current?.();
    stopDrag.current = stop;
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", stop);
    window.addEventListener("blur", stop);
    window.addEventListener("contextmenu", cancel, true);
    window.addEventListener("keydown", escape, true);
  };

  const row = (key: string) => tree.current?.querySelector<HTMLElement>(`[data-row="${key}"]`);

  const fresh = data?.stamp === stamp && wanted.every((key) => lists[key]?.stamp === stamp) && (!needle || found?.stamp === stamp);
  // What has left the lists for good is picked no longer.
  useEffect(() => {
    if (fresh && picking.scope === scope && picked.length !== picking.ids.length) pick(picked);
  }, [fresh, lists, open, found, limits]);
  useEffect(() => {
    if (!focus || !fresh) return;
    setFocus(null);
    // Not away from someone who has gone on to something else.
    const at = document.activeElement;
    if (at !== document.body && (!tree.current?.contains(at) || at?.tagName === "INPUT")) return;
    focus.map(row).find(Boolean)?.focus();
  }, [focus, fresh, data, lists]);

  // A row with the focus can go with a change (an undo): the same one where it is now gets it, or the nearest.
  const before = rowsNow();
  const held = before.indexOf(document.activeElement as HTMLElement);
  const around = held < 0 ? [] : [before[held], ...before.slice(held + 1), ...before.slice(0, held).reverse()].map((r) => r.dataset.row!);
  useLayoutEffect(() => {
    if (held >= 0 && document.activeElement === document.body) setFocus((f) => f ?? around);
  });

  /** Runs a change and tells what it did; a refusal is shown. */
  const file = (call: () => Promise<Filing>, text: string, then: (f: Filing) => string[]) => {
    p.onError(null);
    const answer = call();
    const at = changes.began();
    void answer
      .then((filing) => {
        if (!filing.folders.length && !filing.entries.length) return p.onUnchanged(at);
        p.onFiled(filing, text, at);
        setFocus(then(filing));
      })
      .catch((err) => {
        p.onUnchanged(at);
        p.onError(errorMessage(err));
      });
  };

  const folderOf = (entry: string) => visible.get(entry)?.folder ?? "";
  const moveText = (what: Move, to: string | null) =>
    to !== null
      ? T.folders.moved(named(what.name), nameOf(to))
      : what.folder
        ? T.folders.moved(named(what.name), T.folders.theTop)
        : what.entries.length > 1
          ? T.folders.takenOutMany(what.name)
          : T.folders.takenOut(named(what.name));
  const move = (what: Move, to: string | null) => {
    const own = what.folder ? `f:${what.folder}` : `e:${what.entries[0]}`;
    reveal(to ? path(to) : what.folder ? [] : [UNFILED]);
    file(
      () => moveToFolder(what.entries, what.folder ? [what.folder] : [], to),
      moveText(what, to),
      () => [own, to ? `f:${to}` : "u:"],
    );
  };
  /** Several entries are called by their number; those already there are left out of it. */
  const several = (ids: string[]): Move => ({ entries: ids, name: ids.length > 1 ? T.common.count(ids.length) : (visible.get(ids[0])?.name ?? "") });

  const freeName = (parent: string | null) => {
    // The name in the open box counts: it is about to be made.
    const typed = naming?.parent === parent ? [naming.text.trim()] : [];
    const taken = new Set([...under(parent).map((f) => f.name), ...typed].map((name) => name.toLowerCase()));
    let name: string = T.folders.newFolder;
    for (let n = 2; taken.has(name.toLowerCase()); n++) name = T.folders.newFolderNumbered(n);
    return name;
  };
  const boxes = useRef(0);
  /** The box now open, for answers that come later. */
  const openBox = useRef<number | undefined>(undefined);
  openBox.current = naming?.key;
  const pressed = useRef(false);
  useEffect(() => {
    const down = () => (pressed.current = true);
    const up = () => (pressed.current = false);
    window.addEventListener("mousedown", down, true);
    window.addEventListener("mouseup", up, true);
    return () => {
      window.removeEventListener("mousedown", down, true);
      window.removeEventListener("mouseup", up, true);
    };
  }, []);
  const startNaming = (parent: string | null, then?: Move) => {
    p.onClearFilter();
    reveal(path(parent));
    setNaming({ key: ++boxes.current, parent, text: freeName(parent), then });
  };
  const rename = (id: string) => {
    const f = byId.get(id);
    if (f) setNaming({ key: ++boxes.current, id, parent: f.parent_id, text: f.name });
  };
  const committing = useRef(new Set<number>());
  /** As of the last render, for answers that come later. */
  const now = useRef(p);
  now.current = p;
  const shut = (key: number) => setNaming((n) => (n?.key === key ? null : n));
  /** Keeps the name typed. `left`: the box lost the focus, which stays where it went. */
  const commit = (left: boolean) => {
    if (!naming || committing.current.has(naming.key)) return;
    const { key, id, parent, text, then } = naming;
    const name = text.trim();
    const was = id ? byId.get(id)?.name : undefined;
    if (id && name === was) {
      shut(key);
      if (!left) setFocus([`f:${id}`]);
      return;
    }
    committing.current.add(key);
    p.onError(null);
    const answer = id ? renameFolder(id, text) : createFolder(text, parent);
    const at = changes.began();
    void answer
      .then((made) => {
        shut(key);
        const own = id ?? made.folders[0]?.id;
        if (!left) setFocus([`f:${own}`]);
        if (!made.folders.length) return p.onUnchanged(at);
        if (id) return p.onFiled(made, T.folders.renamed(was ?? "", name), at);
        if (!then) return p.onFiled(made, T.folders.made(name), at);
        // Made for something to go into: both are undone as one.
        const moved = moveToFolder(then.entries, then.folder ? [then.folder] : [], own);
        const after = changes.began();
        return moved.then(
          (m) => {
            reveal([own]);
            p.onFiled({ folders: [...made.folders, ...m.folders], entries: m.entries }, T.folders.moved(named(then.name), name), after);
            if (!left) setFocus([then.folder ? `f:${then.folder}` : `e:${then.entries[0]}`]);
          },
          (err) => {
            p.onFiled(made, T.folders.made(name), after);
            p.onError(errorMessage(err));
          },
        );
      })
      .catch((err) => {
        p.onUnchanged(at);
        // The box keeps the name and says why. Where it isn't in sight, the toast says it.
        if (openBox.current !== key) return now.current.onError(errorMessage(err));
        if (now.current.away || !tree.current?.querySelector(".naming")) now.current.onNotice(errorMessage(err));
        setNaming((n) => (n?.key === key ? { ...n, problem: errorMessage(err) } : n));
      })
      .finally(() => committing.current.delete(key));
  };
  const commitRef = useRef(commit);
  commitRef.current = commit;
  const blurred = () => {
    if (!pressed.current) return commit(true);
    // Rows move when the box goes: not until the click under way has landed.
    const after = commitRef.current;
    window.addEventListener("mouseup", () => setTimeout(() => after(true)), { once: true });
  };
  const leaveNaming = () => {
    const back = naming!.id ? `f:${naming!.id}` : naming!.parent ? `f:${naming!.parent}` : "u:";
    setNaming(null);
    setFocus([back]);
  };

  const remove = (id: string) => {
    const gone = byId.get(id);
    if (!gone) return;
    const beside = under(gone.parent_id);
    const at = beside.findIndex((f) => f.id === id);
    const next = [beside[at + 1], beside[at - 1]].filter(Boolean).map((f) => `f:${f.id}`);
    file(
      () => deleteFolder(id),
      T.folders.deleted(gone.name),
      () => [...next, gone.parent_id ? `f:${gone.parent_id}` : "u:"],
    );
  };

  /** Without the entries that are there already, so that the count is what moves. */
  const needing = (what: Move, to: string | null) => (what.entries.length > 1 ? several(what.entries.filter((id) => folderOf(id) !== (to ?? ""))) : what);
  /** `now`: where it is, or undefined where the entries are in different places. */
  const places = (what: Move, now: string | null | undefined) => {
    const not = new Set(what.folder ? inside(what.folder) : []);
    const walk = (parent: string | null): Folder[] => under(parent).flatMap((f) => [f, ...walk(f.id)]);
    const commands: Command[] = walk(null)
      .filter((f) => !not.has(f.id) && f.id !== now)
      .map((f) => ({ label: f.name, hint: f.parent_id ? nameOf(f.parent_id) : undefined, icon: <FolderIcon {...icon} />, run: () => move(needing(what, f.id), f.id) }));
    if (now !== null) commands.push({ label: what.folder ? T.folders.topLevel : T.folders.unfiled, icon: <Inbox {...icon} />, run: () => move(needing(what, null), null) });
    commands.push({ label: T.folders.newFolderMore, icon: <FolderPlus {...icon} />, run: () => startNaming(null, what) });
    setPalette({ words: { title: T.folders.moveTitle(named(what.name)), find: T.folders.findPlace, count: T.folders.places, run: T.folders.moveVerb }, commands });
  };

  useImperativeHandle(p.actions, () => ({
    folder: (id) => {
      const f = byId.get(id);
      if (!f) return [];
      return [
        [
          {
            label: T.folders.newEntryHere,
            icon: <Plus {...icon} />,
            run: () =>
              setPalette({
                words: { title: T.folders.newEntryTitle(f.name), find: T.folders.findType, count: T.folders.typeCount, run: T.folders.makeVerb },
                commands: p.types.map((t) => ({ label: t.name, icon: <Plus {...icon} />, run: () => (reveal(path(id)), p.onNewEntry(t.id, id)) })),
              }),
          },
          { label: T.folders.newInside, icon: <FolderPlus {...icon} />, run: () => startNaming(id) },
        ],
        [
          { label: T.folders.rename, keys: "F2", icon: <Pencil {...icon} />, run: () => rename(id) },
          { label: T.folders.move, icon: <FolderInput {...icon} />, run: () => places({ entries: [], folder: id, name: f.name }, f.parent_id) },
        ],
        [
          { label: T.folders.openAll, icon: <ListTree {...icon} />, run: () => reveal(inside(id)) },
          { label: T.folders.closeAll, icon: <ChevronsDownUp {...icon} />, run: () => setOpen([]) },
        ],
        [{ label: T.folders.delete, icon: <Trash2 {...icon} />, run: () => remove(id) }],
      ];
    },
    entry: (id, name, folder) => [
      { label: T.folders.move, icon: <FolderInput {...icon} />, run: () => places({ entries: [id], name }, folder || null) },
      ...(folder ? [{ label: T.folders.takeOut, icon: <FolderOutput {...icon} />, run: () => move({ entries: [id], name }, null) }] : []),
      { label: T.folders.showByType, icon: <ArrowUpRight {...icon} />, run: () => p.onShowByType(id) },
    ],
    many: (id) => {
      if (picked.length < 2 || !picked.includes(id)) return null;
      const all = several(picked);
      const same = picked.every((x) => folderOf(x) === folderOf(picked[0]));
      return [
        [
          { label: T.folders.move, icon: <FolderInput {...icon} />, run: () => places(all, same ? folderOf(picked[0]) || null : undefined) },
          ...(picked.some(folderOf) ? [{ label: T.folders.takeOutMany, icon: <FolderOutput {...icon} />, run: () => move(needing(all, null), null) }] : []),
          { label: T.workspace.archiveCan, icon: <Archive {...icon} />, run: () => p.onArchive(picked) },
        ],
      ];
    },
    newFolder: () => startNaming(null),
  }));

  /** The row's own right-click menu, for a finger and for who doesn't know of it. */
  const dots = (name: string) => (
    <button
      type="button"
      className="more"
      aria-label={T.folders.actions(name)}
      onClick={(e) => {
        const at = e.currentTarget.getBoundingClientRect();
        e.currentTarget.focus(); // WebKit doesn't by itself
        e.currentTarget.previousElementSibling!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: at.left, clientY: at.bottom }));
      }}
    >
      <MoreHorizontal size={16} aria-hidden="true" />
    </button>
  );

  const entryRows = (key: string) => {
    const list = listFor(key);
    const limit = limits[key] ?? PAGE;
    return (
      <>
        {list.slice(0, limit).map((e) => (
          <li key={e.id}>
            <div className="line">
              <button
                type="button"
                data-row={`e:${e.id}`}
                data-picture={`entry:${e.id}`}
                data-name={e.name}
                data-filed={key}
                aria-current={p.active === e.id ? "page" : undefined}
                aria-describedby={picked.includes(e.id) ? "picked-entry" : undefined}
                data-title={picked.length > 1 && picked.includes(e.id) ? T.common.count(picked.length) : undefined}
                data-bare={picked.length > 1 && picked.includes(e.id) ? true : undefined}
                className={`tree-item leaf${p.active === e.id ? " selected" : ""}${picked.includes(e.id) ? " picked" : ""}`}
                onClick={(click) => {
                  if (click.ctrlKey || click.metaKey) return toggleEntry(e.id);
                  if (click.shiftKey) return range(from ?? `e:${e.id}`, `e:${e.id}`);
                  pick([], `e:${e.id}`, true);
                  p.onOpen(e);
                }}
                // A menu on a row that isn't picked is about that row alone.
                onContextMenu={() => picked.includes(e.id) || pick([], `e:${e.id}`)}
              >
                <span className="grow">{named(e.name)}{e.perhaps && <Perhaps />}</span>
              </button>
              {dots(named(e.name))}
            </div>
          </li>
        ))}
        {list.length > limit && (
          <li>
            <button
              type="button"
              className="tree-item link more-entries"
              onClick={() => {
                setLimits((l) => ({ ...l, [key]: limit + PAGE }));
                // The button goes with the last batch.
                if (list.length <= limit + PAGE) setFocus([`e:${list[limit].id}`]);
              }}
            >
              {T.folders.more}
            </button>
          </li>
        )}
      </>
    );
  };

  const box = () => (
    <div key={naming!.key} className="naming">
      <div className="line">
        <FolderOpen size={15} aria-hidden="true" />
        <input
          autoFocus
          aria-label={T.folders.name}
          aria-invalid={!!naming!.problem}
          value={naming!.text}
          onFocus={(e) => !naming!.typed && e.target.select()}
          onChange={(e) => setNaming({ ...naming!, text: e.target.value, typed: true, problem: undefined })}
          onBlur={(e) => document.activeElement !== e.target && blurred()}
          onKeyDown={(e) => {
            if (e.key !== "Enter" && e.key !== "Escape") return;
            e.preventDefault();
            e.stopPropagation();
            if (e.key === "Escape") leaveNaming();
            else if (!e.nativeEvent.isComposing) commit(false);
          }}
        />
      </div>
      {naming!.problem && <p role="alert" className="side-problem">{naming!.problem}</p>}
    </div>
  );

  const folderRows = (parent: string | null, depth: number) =>
    under(parent)
      .filter((f) => show(f.id))
      .map((f) => (
        <li key={f.id} data-drop={f.id}>
          {naming?.id === f.id ? (
            box()
          ) : (
            <div className={`line${drag?.over === f.id ? " drop" : ""}`}>
              <button
                type="button"
                data-row={`f:${f.id}`}
                data-picture={`folder:${f.id}`}
                data-name={f.name}
                data-bare
                aria-expanded={isOpen(f.id)}
                data-forced={forced(f.id) || undefined}
                className="tree-item folder"
                onClick={() => toggle(f.id)}
              >
                {isOpen(f.id) ? <FolderOpen size={15} aria-hidden="true" /> : <FolderIcon size={15} aria-hidden="true" />}
                <span className="grow">{f.name}</span> <span className="count">{full(f.id) ? f.count : (hitCount.get(f.id) ?? f.count)}</span>
              </button>
              {dots(f.name)}
            </div>
          )}
          {isOpen(f.id) && level(f.id, depth + 1)}
        </li>
      ));
  /** A folder's inside: folders first, then entries, each by name. */
  const level = (id: string, depth: number) => (
    <ul className={`tree${depth > INDENTS ? " flat" : ""}`}>
      {folderRows(id, depth)}
      {naming && !naming.id && naming.parent === id && <li>{box()}</li>}
      {entryRows(id)}
    </ul>
  );

  /** Ctrl+Space picked the row: the button must not also be pressed when the key comes up. */
  const spaced = useRef(false);
  /** Up and down to the next row, right into a folder, left out of it. */
  const arrows = (e: React.KeyboardEvent) => {
    const at = (e.target as HTMLElement).closest<HTMLElement>("[data-row]");
    if (!at) return;
    const key = at.dataset.row!;
    if (e.key === "Escape" && picked.length) {
      e.preventDefault();
      e.stopPropagation();
      return pick([]);
    }
    if (e.key === " " && e.ctrlKey && key.startsWith("e:")) {
      e.preventDefault();
      spaced.current = true;
      return toggleEntry(key.slice(2));
    }
    if (e.shiftKey && !e.altKey && !e.ctrlKey && !e.metaKey && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
      e.preventDefault();
      const next = rowsNow()[rowsNow().indexOf(at) + (e.key === "ArrowDown" ? 1 : -1)];
      if (!next) return;
      range(picked.length && from ? from : key, next.dataset.row!);
      return next.focus();
    }
    // With Alt, Ctrl or Shift the arrows are someone else's (Back and Forward).
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    if (e.key === "F2" && at.dataset.row!.startsWith("f:")) {
      e.preventDefault();
      return rename(at.dataset.row!.slice(2));
    }
    const rows = [...tree.current!.querySelectorAll<HTMLElement>("[data-row]")];
    const i = rows.indexOf(at);
    const expanded = at.getAttribute("aria-expanded");
    let to: HTMLElement | null | undefined;
    if (e.key === "ArrowDown") to = rows[i + 1];
    else if (e.key === "ArrowUp") to = rows[i - 1];
    else if (e.key === "ArrowRight" && expanded === "false") at.click();
    else if (e.key === "ArrowRight" && expanded === "true") to = rows[i + 1];
    else if (e.key === "ArrowLeft" && expanded === "true" && !at.dataset.forced) at.click();
    else if (e.key === "ArrowLeft") to = at.closest("ul")!.closest("li")?.querySelector<HTMLElement>("[data-row]");
    else return;
    e.preventDefault();
    to?.focus();
  };

  if (!p.visible) return null;
  const unfiled = data?.stamp.startsWith(scope) ? data.value.unfiled : 0;
  return (
    <div
      ref={tree}
      className="folders"
      onKeyDown={arrows}
      onKeyUp={(e) => {
        if (e.key !== " " || !spaced.current) return;
        spaced.current = false;
        e.preventDefault();
      }}
      onPointerDown={press}
    >
      <ul className="tree">
        {folderRows(null, 0)}
        {naming && !naming.id && naming.parent === null && <li>{box()}</li>}
        {show(UNFILED) && (
          <li className="unfiled" data-drop={UNFILED}>
            <div className={`line${drag?.over === UNFILED ? " drop" : ""}`}>
              <button type="button" data-row="u:" aria-expanded={isOpen(UNFILED)} data-forced={forced(UNFILED) || undefined} className="tree-item folder" onClick={() => toggle(UNFILED)}>
                <Inbox size={15} aria-hidden="true" />
                <span className="grow">{T.folders.unfiled}</span> <span className="count">{needle ? hitCount.get(UNFILED) : unfiled}</span>
              </button>
            </div>
            {isOpen(UNFILED) && <ul className="tree">{entryRows(UNFILED)}</ul>}
          </li>
        )}
      </ul>
      {drag?.what.folder && byId.get(drag.what.folder)?.parent_id && (
        <div className={`line top-drop${drag.over === TOP ? " drop" : ""}`} data-drop={TOP}>
          {T.folders.topLevel}
        </div>
      )}
      <p aria-live="polite" className={picked.length ? "side-empty" : "sr-only"}>
        {picked.length > 0 && T.folders.selected(picked.length)}
      </p>
      <span id="picked-entry" hidden>
        {T.folders.isSelected}
      </span>
      {drag &&
        createPortal(
          <div className="drag-chip popup" aria-hidden="true" ref={chip} style={{ left: pointer.current.x + 14, top: pointer.current.y + 10 }}>
            {drag.what.folder ? <FolderIcon {...icon} /> : <FileText {...icon} />}
            {named(drag.what.name)}
          </div>,
          document.body,
        )}
      {hits && !hits.entries.length && !hits.folders.length && <p className="side-empty">{T.folders.nothing}</p>}
      {hits?.more && <p className="side-empty">{T.folders.tooMany}</p>}
      {palette &&
        createPortal(
          // Its keys are its own, not the drawer's.
          <div onKeyDown={(e) => e.stopPropagation()}>
            <Palette words={palette.words} commands={palette.commands} onClose={() => setPalette(null)} />
          </div>,
          document.body,
        )}
    </div>
  );
}
