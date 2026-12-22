import { ArrowUpRight, ChevronsDownUp, Folder as FolderIcon, FolderInput, FolderOpen, FolderOutput, FolderPlus, Inbox, ListTree, MoreHorizontal, Pencil, Plus, Trash2 } from "lucide-react";
import { type RefObject, useEffect, useImperativeHandle, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { changes, createFolder, deleteFolder, type EntrySummary, errorMessage, type Filing, filterFiled, type FiledMatches, type Folder, folderEntries, type Folders, listFolders, moveToFolder, renameFolder } from "./api";
import { type Command, Palette, type PaletteWords } from "./Commands";
import type { MenuItem, Target } from "./pictures";
import { named } from "./shown";
import { T } from "./texts";

/** What the right-click menu can do with the folders. */
export type FolderActions = {
  folder: (id: string) => MenuItem[][];
  entry: (id: string, name: string, folder: string) => MenuItem[];
  newFolder: () => void;
};

/** A list's key: a folder's id, or this for the entries in none. */
const UNFILED = "";
const PAGE = 200;
/** Deeper than this, rows stop moving right, so that names keep their room. */
const INDENTS = 6;
const icon = { size: 15, "aria-hidden": true } as const;

type Move = { entry?: string; folder?: string; name: string };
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
  onOpen: (e: { id: string; name: string }) => void;
  onNewEntry: (type: string, folder: string) => void;
  onShowByType: (entry: string) => void;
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

  const row = (key: string) => tree.current?.querySelector<HTMLElement>(`[data-row="${key}"]`);

  const fresh = data?.stamp === stamp && wanted.every((key) => lists[key]?.stamp === stamp) && (!needle || found?.stamp === stamp);
  useEffect(() => {
    if (!focus || !fresh) return;
    setFocus(null);
    // Not away from someone who has gone on to something else.
    const at = document.activeElement;
    if (at !== document.body && (!tree.current?.contains(at) || at?.tagName === "INPUT")) return;
    focus.map(row).find(Boolean)?.focus();
  }, [focus, fresh, data, lists]);

  // A row with the focus can go with a change (an undo): the same one where it is now gets it, or the nearest.
  const rowsNow = () => [...(tree.current?.querySelectorAll<HTMLElement>("[data-row]") ?? [])];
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

  const move = (what: Move, to: string | null) => {
    const own = what.entry ? `e:${what.entry}` : `f:${what.folder}`;
    reveal(to ? path(to) : what.entry ? [UNFILED] : []);
    const text = to !== null ? T.folders.moved(named(what.name), nameOf(to)) : what.entry ? T.folders.takenOut(named(what.name)) : T.folders.moved(named(what.name), T.folders.theTop);
    file(
      () => moveToFolder(what.entry ? [what.entry] : [], what.folder ? [what.folder] : [], to),
      text,
      () => [own, to ? `f:${to}` : "u:"],
    );
  };

  const freeName = (parent: string | null) => {
    const taken = new Set(under(parent).map((f) => f.name.toLowerCase()));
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
        const moved = moveToFolder(then.entry ? [then.entry] : [], then.folder ? [then.folder] : [], own);
        const after = changes.began();
        return moved.then(
          (m) => {
            reveal([own]);
            p.onFiled({ folders: [...made.folders, ...m.folders], entries: m.entries }, T.folders.moved(named(then.name), name), after);
            if (!left) setFocus([then.entry ? `e:${then.entry}` : `f:${then.folder}`]);
          },
          (err) => {
            p.onFiled(made, T.folders.made(name), after);
            p.onError(errorMessage(err));
          },
        );
      })
      .catch((err) => {
        p.onUnchanged(at);
        // The box keeps the name and says why, unless another has taken its place.
        if (openBox.current !== key) return p.onError(errorMessage(err));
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

  const places = (what: Move, now: string | null) => {
    const not = new Set(what.folder ? inside(what.folder) : []);
    const walk = (parent: string | null): Folder[] => under(parent).flatMap((f) => [f, ...walk(f.id)]);
    const commands: Command[] = walk(null)
      .filter((f) => !not.has(f.id) && f.id !== now)
      .map((f) => ({ label: f.name, hint: f.parent_id ? nameOf(f.parent_id) : undefined, icon: <FolderIcon {...icon} />, run: () => move(what, f.id) }));
    if (now !== null) commands.push({ label: what.folder ? T.folders.topLevel : T.folders.unfiled, icon: <Inbox {...icon} />, run: () => move(what, null) });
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
          { label: T.folders.move, icon: <FolderInput {...icon} />, run: () => places({ folder: id, name: f.name }, f.parent_id) },
        ],
        [
          { label: T.folders.openAll, icon: <ListTree {...icon} />, run: () => reveal(inside(id)) },
          { label: T.folders.closeAll, icon: <ChevronsDownUp {...icon} />, run: () => setOpen([]) },
        ],
        [{ label: T.folders.delete, icon: <Trash2 {...icon} />, run: () => remove(id) }],
      ];
    },
    entry: (id, name, folder) => [
      { label: T.folders.move, icon: <FolderInput {...icon} />, run: () => places({ entry: id, name }, folder || null) },
      ...(folder ? [{ label: T.folders.takeOut, icon: <FolderOutput {...icon} />, run: () => move({ entry: id, name }, null) }] : []),
      { label: T.folders.showByType, icon: <ArrowUpRight {...icon} />, run: () => p.onShowByType(id) },
    ],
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
    const matched = hitsIn.get(key);
    const loaded = lists[key]?.stamp.startsWith(scope) ? lists[key].value : undefined;
    // While filtering only the matches, unless the folder's own name was found; they stand in until it has loaded.
    const list = needle && forced(key) && !full(key) ? (matched ?? []) : (loaded ?? matched ?? []);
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
                className={`tree-item leaf${p.active === e.id ? " selected" : ""}`}
                onClick={() => p.onOpen(e)}
              >
                <span className="grow">{named(e.name)}</span>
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
    <div className="naming">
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
        <li key={f.id}>
          {naming?.id === f.id ? (
            box()
          ) : (
            <div className="line">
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

  /** Up and down to the next row, right into a folder, left out of it. */
  const arrows = (e: React.KeyboardEvent) => {
    const at = (e.target as HTMLElement).closest<HTMLElement>("[data-row]");
    // With Alt, Ctrl or Shift the arrows are someone else's (Back and Forward).
    if (!at || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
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
    <div ref={tree} className="folders" onKeyDown={arrows}>
      <ul className="tree">
        {folderRows(null, 0)}
        {naming && !naming.id && naming.parent === null && <li>{box()}</li>}
        {show(UNFILED) && (
          <li className="unfiled">
            <div className="line">
              <button type="button" data-row="u:" aria-expanded={isOpen(UNFILED)} data-forced={forced(UNFILED) || undefined} className="tree-item folder" onClick={() => toggle(UNFILED)}>
                <Inbox size={15} aria-hidden="true" />
                <span className="grow">{T.folders.unfiled}</span> <span className="count">{needle ? hitCount.get(UNFILED) : unfiled}</span>
              </button>
            </div>
            {isOpen(UNFILED) && <ul className="tree">{entryRows(UNFILED)}</ul>}
          </li>
        )}
      </ul>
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
