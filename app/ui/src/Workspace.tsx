import { Archive, ArrowLeft, ArrowRight, BookOpen, Check, ChevronDown, ChevronRight, FileClock, Keyboard, History, LogOut, Map as MapIcon, Network, PanelRightClose, PanelRightOpen, Pencil, Plus, Redo2, RotateCcw, Search, SquareChevronRight, SunMoon, Undo2, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  archiveEntry,
  beforeClose,
  type Category,
  createEntry,
  createType,
  type Entry,
  type EntrySummary,
  errorMessage,
  getEntry,
  listCategories,
  listArchived,
  listEntries,
  listTimelines,
  restoreEntry,
  type TimelineInfo,
  type UniverseInfo,
  type UnusedFiles,
  unusedFiles,
} from "./api";
import Backups from "./Backups";
import { type Command, Palette, ShortcutsDialog } from "./Commands";
import Export from "./Export";
import EntryHistory, { HistorySetting } from "./History";
import { DeleteDialog, EntryArticle, EntryDetails, useEntryEditor } from "./EntryEditor";
import { type MenuItem, PageMenu, type Target, useAllPictures } from "./pictures";
import SearchDialog from "./Search";
import { type CommandId, keysOf, useShortcuts } from "./shortcuts";
import Terrain from "./Terrain";
import { useTheme } from "./theme";
import ThemeButton from "./ThemeButton";
import TypeEditor from "./TypeEditor";
import { useUndo } from "./undo";

type Tab = { id: string; name: string };
const OVERVIEW = "overview";
/** Category pages share the tab strip with articles; their ids carry this prefix (entity ids never do). */
const TYPE = "type:";
/** A type's editor tab. */
const EDIT = "edit:";

/** The open universe (direction C): sidebar by category, tabbed articles, details panel; types are edited in their own tab. */
export default function Workspace({ universe, onClose }: { universe: UniverseInfo; onClose: () => void }) {
  const [timelines, setTimelines] = useState<TimelineInfo[]>([]);
  const [timeline, setTimeline] = useState("canon");
  const [categories, setCategories] = useState<Category[] | null>(null);
  // Bumped after a type change so the sidebar and cached entry lists reload.
  const [revision, setRevision] = useState(0);
  const [newType, setNewType] = useState<{ name: string; parent: string } | null>(null);
  const [expanded, setExpanded] = useState<string[]>([]);
  const [entries, setEntries] = useState<Record<string, EntrySummary[]>>({});
  const [filter, setFilter] = useState("");
  const [searching, setSearching] = useState(false);
  const [dialog, setDialog] = useState<"palette" | "shortcuts" | null>(null);
  const shortcuts = useShortcuts();
  /** What was just undone or redone, for a few seconds. */
  const [notice, setNotice] = useState<{ text: string; at: number } | null>(null);
  const say = (text: string) => setNotice({ text, at: Date.now() });
  useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(null), 5000);
    return () => clearTimeout(timer);
  }, [notice]);
  const [tabs, setTabs] = useState<Tab[]>([]);
  // Browser-style history of pages visited; the current page is history[pos].
  const [history, setHistory] = useState<Tab[]>([{ id: OVERVIEW, name: "Overview" }]);
  const [pos, setPos] = useState(0);
  const active = history[pos].id;
  const [entry, setEntry] = useState<Entry | null | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);
  // The details panel can be hidden; the choice is kept in local storage (never leaves the machine).
  const [showDetails, setShowDetails] = useState(() => localStorage.getItem("sws.details") !== "hidden");
  const toggleDetails = () =>
    setShowDetails((v) => {
      localStorage.setItem("sws.details", v ? "hidden" : "shown");
      return !v;
    });
  const fail = (err: unknown) => setError(errorMessage(err));

  useEffect(() => {
    listTimelines().then(setTimelines).catch(fail);
  }, [universe.id]);

  // Everything shown is resolved in the selected timeline, so a switch reloads it all; a late answer for
  // the previous timeline is dropped.
  useEffect(() => {
    let live = true;
    setCategories(null);
    setError(null);
    listCategories(timeline)
      .then((c) => live && setCategories(c))
      .catch(fail);
    return () => {
      live = false;
    };
  }, [universe.id, timeline, revision]);

  // Entry lists are cached per timeline and type; `loading` stops a list being asked for twice.
  const needle = filter.trim().toLowerCase();
  const wanted = needle ? (categories ?? []).map((c) => c.type_id) : expanded;
  const loading = useRef(new Set<string>());
  const listOf = (typeId: string) => entries[`${timeline}|${typeId}`];
  useEffect(() => {
    for (const typeId of wanted) {
      const key = `${timeline}|${typeId}`;
      if (entries[key] || loading.current.has(key)) continue;
      loading.current.add(key);
      listEntries(timeline, typeId)
        .then((list) => setEntries((e) => ({ ...e, [key]: list })))
        .catch(fail)
        .finally(() => loading.current.delete(key));
    }
  }, [wanted.join("|"), entries, timeline]);

  useEffect(() => {
    if (editOnLoad.current !== active) editOnLoad.current = null;
    setEntry(undefined);
    setError(null);
    if (active === OVERVIEW || active.startsWith(TYPE) || active.startsWith(EDIT)) return;
    let live = true;
    // What the page being left still has to save comes first: this page may list it under Linked from.
    ed.flush()
      .then(() => getEntry(timeline, active))
      .then((e) => live && setEntry(e))
      .catch(fail);
    return () => {
      live = false;
    };
  }, [active, timeline]);

  const renamePages = (id: string, name: string) => {
    const rename = (t: Tab) => (t.id === id ? { ...t, name } : t);
    setTabs((t) => t.map(rename));
    setHistory((h) => h.map(rename));
  };
  const ed = useEntryEditor(entry, timeline, (saved) => {
    renamePages(saved.id, saved.name);
    setEntries({});
  });
  // Closing the window waits for the waiting save (see onCloseRequest).
  beforeClose.save = ed.flush;
  useEffect(() => () => {
    beforeClose.save = async () => {};
  }, []);
  // A newly created entry opens in edit mode once it has loaded.
  const editOnLoad = useRef<string | null>(null);
  useEffect(() => {
    if (entry && entry.id === editOnLoad.current) {
      editOnLoad.current = null;
      ed.setEditing(true);
    }
  }, [entry]);
  const [deleting, setDeleting] = useState(false);
  const [showHistory, setShowHistory] = useState(false);
  /** What was typed last is saved first, so it is in the history too. */
  const openHistory = () => {
    ed.setEditing(false);
    void ed.flush().then(() => setShowHistory(true));
  };
  const reloadEntry = () => {
    setEntries({});
    setRevision((r) => r + 1);
    getEntry(timeline, active).then(setEntry).catch(fail);
  };

  const step = useUndo();
  /** Undoes (1) or redoes (-1) the last saved change to the open entry. */
  const undo = async (by: 1 | -1) => {
    if (!entry) return;
    const id = entry.id;
    const word = by > 0 ? "undo" : "redo";
    try {
      await ed.flush();
      if (ed.unsaved()) return setError(`Your last change isn't saved, so ${word} would lose it. Try again once it is.`);
      const now = await getEntry(timeline, id);
      if (!now) return;
      if (!now.own_version) return say(`This timeline shows the entry of the timeline it comes from: ${word} it there.`);
      const done = await step(timeline, now, by);
      if (!done) return say(`Nothing to ${word}`);
      renamePages(id, done.saved.entry.name);
      const typing = shownNow.current === `${timeline}|${id}` && ed.unsaved();
      say(typing ? `What you typed meanwhile was kept, so it isn't ${by > 0 ? "undone" : "redone"}.` : `${by > 0 ? "Undone" : "Done again"}: ${done.changes.join(", ")}`);
      setEntries({});
      setRevision((r) => r + 1);
      if (shownNow.current !== `${timeline}|${id}`) return; // the author went on to another page
      ed.setProblems(done.saved.problems);
      setEntry(done.saved.entry);
    } catch (err) {
      fail(err);
    }
  };
  const shownNow = useRef("");
  shownNow.current = `${timeline}|${active}`;

  const toggle = (typeId: string) =>
    setExpanded((x) => (x.includes(typeId) ? x.filter((t) => t !== typeId) : [...x, typeId]));
  const open = (e: { id: string; name: string }) => {
    const page = { id: e.id, name: e.name };
    if (page.id !== OVERVIEW) setTabs((t) => (t.some((x) => x.id === page.id) ? t : [...t, page]));
    if (page.id === active) return;
    setHistory((h) => [...h.slice(0, pos + 1), page]);
    setPos(pos + 1);
  };
  const openCategory = (c: Category) => {
    setExpanded((x) => (x.includes(c.type_id) ? x : [...x, c.type_id]));
    open({ id: TYPE + c.type_id, name: c.name });
  };
  const closeTab = (id: string) => {
    setTabs((t) => t.filter((x) => x.id !== id));
    if (active === id) open({ id: OVERVIEW, name: "Overview" });
  };
  const editType = (typeId: string, name: string) => open({ id: EDIT + typeId, name: `Edit ${name}` });
  const typeChanged = (typeId: string, name: string) => {
    setEntries({});
    setRevision((r) => r + 1);
    const rename = (t: Tab) =>
      t.id === TYPE + typeId ? { ...t, name } : t.id === EDIT + typeId ? { ...t, name: `Edit ${name}` } : t;
    setTabs((t) => t.map(rename));
    setHistory((h) => h.map(rename));
  };
  /** Closes pages that no longer exist and drops them from history, so Back can't return to them. */
  const dropPages = (gone: (t: Tab) => boolean) => {
    setTabs((t) => t.filter((x) => !gone(x)));
    const kept = history.filter((x, i) => i === 0 || !gone(x));
    setHistory([...kept, ...(kept[kept.length - 1].id === OVERVIEW ? [] : [{ id: OVERVIEW, name: "Overview" }])]);
    setPos(kept[kept.length - 1].id === OVERVIEW ? kept.length - 1 : kept.length);
    setEntries({});
    setRevision((r) => r + 1);
  };
  const typeDeleted = (typeId: string) => dropPages((t) => t.id === TYPE + typeId || t.id === EDIT + typeId);
  const newEntry = (typeId: string) =>
    createEntry(typeId, timeline, "Untitled entry")
      .then((e) => {
        editOnLoad.current = e.id;
        setEntries({});
        setRevision((r) => r + 1);
        open(e);
      })
      .catch(fail);
  const submitNewType = () => {
    if (!newType?.name.trim()) return;
    createType(newType.name.trim(), newType.parent || null)
      .then((t) => {
        setNewType(null);
        setRevision((r) => r + 1);
        editType(t.id, t.name);
      })
      .catch(fail);
  };
  const matches = (e: EntrySummary) => [e.name, ...e.aliases].some((n) => n.toLowerCase().includes(needle));
  const visible = (list: EntrySummary[]) => (needle ? list.filter(matches) : list);
  /** Back and forward reopen a page's tab if it was closed since. */
  const go = (step: number) => {
    const to = pos + step;
    if (to < 0 || to >= history.length || document.querySelector("[aria-modal]")) return;
    const page = history[to];
    if (page.id !== OVERVIEW) setTabs((t) => (t.some((x) => x.id === page.id) ? t : [...t, page]));
    setPos(to);
  };
  const goRef = useRef(go);
  goRef.current = go;
  /** What the keys do right now; read by the handler, which is set up once. */
  const press = useRef<(id: CommandId) => void>(() => {});
  const keys = useRef(shortcuts);
  keys.current = shortcuts;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const pressed = !e.defaultPrevented && keysOf(e);
      if (!pressed) return;
      let id = (Object.keys(keys.current) as CommandId[]).find((c) => keys.current[c] === pressed);
      if (!id && pressed === "Ctrl+Shift+Z") id = "redo";
      if (!id) return;
      // Text boxes undo by themselves.
      const inText = (e.target as Element | null)?.closest?.("input:not([type=checkbox]), textarea, [contenteditable=true], .body-source");
      if (inText && (pressed === "Ctrl+Z" || pressed === "Ctrl+Y" || pressed === "Ctrl+Shift+Z")) return;
      e.preventDefault();
      // Once per press, however long, and not on top of a question or menu that waits for an answer.
      if (!e.repeat && !document.querySelector("[aria-modal], [role=menu]")) press.current(id);
    };
    // Mouse side buttons: 3 is back, 4 is forward.
    const onMouse = (e: MouseEvent) => {
      if (e.button === 3 || e.button === 4) {
        e.preventDefault();
        goRef.current(e.button === 3 ? -1 : 1);
      }
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("mouseup", onMouse);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mouseup", onMouse);
    };
  }, []);
  // The map belongs to the page: it scrolls away with it, and each page starts at its top.
  const backdrop = useRef<HTMLDivElement>(null);
  const page = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (page.current) page.current.scrollTop = 0;
    if (backdrop.current) backdrop.current.style.translate = "";
    document.querySelector(".tab.active")?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  }, [active]);
  const activeTabName = tabs.find((t) => t.id === active)?.name;
  const owner = active === OVERVIEW ? "universe" : active.includes(":") ? active.replace(EDIT, TYPE) : `entry:${active}`;
  const [theme, toggleTheme] = useTheme();
  const leave = () => void ed.flush().finally(onClose);

  const typeHere = active.startsWith(TYPE) ? active.slice(TYPE.length) : active.startsWith(EDIT) ? active.slice(EDIT.length) : entry?.type_id;
  const icon = { size: 15, "aria-hidden": true } as const;
  /** Everything that can be done where the author is: the list of commands, and what the shortcuts run. */
  const commands = (): Command[] => {
    const here = !!entry && entry.id === active;
    const reload = (change: Promise<unknown>) => void change.then(reloadEntry).catch(fail);
    const types = [...(categories ?? [])].sort((a, b) => Number(b.type_id === typeHere) - Number(a.type_id === typeHere));
    return [
      ...(here
        ? ([
            { id: "undo", label: "Undo", icon: <Undo2 {...icon} />, run: () => void undo(1) },
            { id: "redo", label: "Redo", icon: <Redo2 {...icon} />, run: () => void undo(-1) },
            ...(ed.editing
              ? [{ id: "edit", label: "Done editing", icon: <Check {...icon} />, run: ed.done }]
              : entry.archived
                ? [{ label: "Restore from the archive", icon: <RotateCcw {...icon} />, run: () => reload(restoreEntry(entry.id)) }]
                : [
                    { id: "edit", label: `Edit ${entry.name}`, icon: <Pencil {...icon} />, run: () => ed.setEditing(true) },
                    { label: `Archive ${entry.name} (can be restored)`, icon: <Archive {...icon} />, run: () => reload(archiveEntry(entry.id)) },
                  ]),
            { id: "history", label: `History of ${entry.name}`, icon: <FileClock {...icon} />, run: openHistory },
          ] as Command[])
        : []),
      { id: "search", label: "Search", icon: <Search {...icon} />, run: () => setSearching(true) },
      ...types.map((t): Command => ({ id: t.type_id === typeHere ? "newEntry" : undefined, label: `New entry in ${t.name}`, icon: <Plus {...icon} />, run: () => void newEntry(t.type_id) })),
      { label: "New type", icon: <Plus {...icon} />, run: () => setNewType((t) => t ?? { name: "", parent: "" }) },
      ...types.map((t): Command => ({ label: `Open ${t.name}`, icon: <BookOpen {...icon} />, run: () => openCategory(t) })),
      ...types.map((t): Command => ({ label: `Edit type ${t.name}`, icon: <Pencil {...icon} />, run: () => editType(t.type_id, t.name) })),
      ...(active !== OVERVIEW
        ? ([
            { id: "overview", label: "Overview", icon: <BookOpen {...icon} />, run: () => open({ id: OVERVIEW, name: "Overview" }) },
            { id: "closePage", label: "Close page", icon: <X {...icon} />, run: () => closeTab(active) },
            { id: "details", label: showDetails ? "Hide details" : "Show details", icon: showDetails ? <PanelRightClose {...icon} /> : <PanelRightOpen {...icon} />, run: toggleDetails },
          ] as Command[])
        : []),
      ...(pos > 0 ? ([{ id: "back", label: "Back", icon: <ArrowLeft {...icon} />, run: () => go(-1) }] as Command[]) : []),
      ...(pos < history.length - 1 ? ([{ id: "forward", label: "Forward", icon: <ArrowRight {...icon} />, run: () => go(1) }] as Command[]) : []),
      { id: "theme", label: theme === "dark" ? "Light mode" : "Dark mode", icon: <SunMoon {...icon} />, run: toggleTheme },
      { label: "Keyboard shortcuts", icon: <Keyboard {...icon} />, run: () => setDialog("shortcuts") },
      { label: "Close universe", icon: <LogOut {...icon} />, run: leave },
    ];
  };
  press.current = (id) => (id === "palette" ? setDialog("palette") : commands().find((c) => c.id === id)?.run());

  /** The right-click menu: what can be done with a card or sidebar line, or with the page itself. */
  const menu = (at: Target, isCard: boolean): MenuItem[][] => {
    const id = at.owner.replace(/^(type|entry):/, "");
    const shared = (change: Promise<unknown>) =>
      void change.then(() => (id === active ? reloadEntry() : (setEntries({}), setRevision((r) => r + 1)))).catch(fail);
    const own: MenuItem[] = [];
    if (at.owner.startsWith(TYPE)) {
      const type = { type_id: id, name: at.name } as Category;
      if (isCard) own.push({ label: "Open", icon: <BookOpen size={15} aria-hidden="true" />, run: () => openCategory(type) });
      own.push({ label: "New entry", keys: id === typeHere ? shortcuts.newEntry : "", icon: <Plus size={15} aria-hidden="true" />, run: () => void newEntry(id) });
      if (active !== EDIT + id) own.push({ label: "Edit type", icon: <Pencil size={15} aria-hidden="true" />, run: () => editType(id, at.name) });
    } else if (at.owner.startsWith("entry:") && (isCard || entry?.id === id)) {
      const archived = isCard && id !== entry?.id ? at.archived : entry?.archived;
      const here = id === active && !!entry;
      if (!here) own.push({ label: "Open", icon: <BookOpen size={15} aria-hidden="true" />, run: () => open({ id, name: at.name }) });
      if (here && ed.editing) own.push({ label: "Done editing", keys: shortcuts.edit, icon: <Check size={15} aria-hidden="true" />, run: () => void ed.done() });
      else if (!archived)
        own.push({
          label: "Edit",
          keys: here ? shortcuts.edit : "",
          icon: <Pencil size={15} aria-hidden="true" />,
          run: () => {
            if (here) return ed.setEditing(true);
            editOnLoad.current = id;
            open({ id, name: at.name });
          },
        });
      if (here) own.push({ label: "History", keys: shortcuts.history, icon: <FileClock size={15} aria-hidden="true" />, run: openHistory });
      if (archived) own.push({ label: "Restore", icon: <RotateCcw size={15} aria-hidden="true" />, run: () => shared(restoreEntry(id)) });
      else if (!(here && ed.editing)) own.push({ label: "Archive (can be restored)", icon: <Archive size={15} aria-hidden="true" />, run: () => shared(archiveEntry(id)) });
    }
    if (isCard) return [own];
    return [
      own,
      [
        ...(pos > 0 ? [{ label: "Back", keys: shortcuts.back, icon: <ArrowLeft size={15} aria-hidden="true" />, run: () => go(-1) }] : []),
        ...(pos < history.length - 1 ? [{ label: "Forward", keys: shortcuts.forward, icon: <ArrowRight size={15} aria-hidden="true" />, run: () => go(1) }] : []),
        ...(entry && entry.id === active
          ? [
              { label: "Undo", keys: shortcuts.undo, icon: <Undo2 size={15} aria-hidden="true" />, run: () => void undo(1) },
              { label: "Redo", keys: shortcuts.redo, icon: <Redo2 size={15} aria-hidden="true" />, run: () => void undo(-1) },
            ]
          : []),
        { label: "All commands", keys: shortcuts.palette, icon: <SquareChevronRight size={15} aria-hidden="true" />, run: () => setDialog("palette") },
        { label: "Search", keys: shortcuts.search, icon: <Search size={15} aria-hidden="true" />, run: () => setSearching(true) },
        { label: "New type", icon: <Plus size={15} aria-hidden="true" />, run: () => setNewType((t) => t ?? { name: "", parent: "" }) },
      ],
      [
        { label: theme === "dark" ? "Light mode" : "Dark mode", keys: shortcuts.theme, icon: <SunMoon size={15} aria-hidden="true" />, run: toggleTheme },
        { label: "Close universe", icon: <LogOut size={15} aria-hidden="true" />, run: leave },
      ],
    ];
  };
  const activeCategory = active.startsWith(TYPE) ? categories?.find((c) => TYPE + c.type_id === active) : undefined;

  return (
    <div className={`workspace${active !== OVERVIEW && !active.startsWith(EDIT) && showDetails ? "" : " no-details"}`}>
      <div ref={backdrop} className={`backdrop${ed.editing || active.startsWith(EDIT) ? " low" : ""}`}>
        <Terrain owner={owner} seed={active === OVERVIEW ? universe.id : active.replace(/^(type|edit):/, "")} zoom={active === OVERVIEW ? 150 : active.includes(":") ? 170 : 250} />
      </div>
      {searching && <SearchDialog timeline={timeline} types={categories ?? []} save={ed.flush} onOpen={open} onClose={() => setSearching(false)} />}
      {dialog === "palette" && <Palette commands={commands()} onClose={() => setDialog(null)} />}
      {dialog === "shortcuts" && <ShortcutsDialog onClose={() => setDialog(null)} />}
      <p aria-live="polite" className={notice ? "toast" : "sr-only"}>{notice && <span key={notice.at}>{notice.text}</span>}</p>
      <header className="topbar">
        <span className="brand">{universe.name}</span>
        <span className="nav">
          <button type="button" className="ghost icon" aria-label="Back" title={shortcuts.back ? `Back (${shortcuts.back})` : "Back"} aria-disabled={pos === 0} onClick={() => go(-1)}>
            <ArrowLeft size={16} aria-hidden="true" />
          </button>
          <button
            type="button"
            className="ghost icon"
            aria-label="Forward"
            title={shortcuts.forward ? `Forward (${shortcuts.forward})` : "Forward"}
            aria-disabled={pos === history.length - 1}
            onClick={() => go(1)}
          >
            <ArrowRight size={16} aria-hidden="true" />
          </button>
        </span>
        <button type="button" className="search" title="Search" onClick={() => setSearching(true)}>
          <Search size={15} aria-hidden="true" /> Search everything {shortcuts.search && <kbd aria-hidden="true">{shortcuts.search}</kbd>}
        </button>
        <span className="spacer" />
        <label className="timeline">
          <History size={15} aria-hidden="true" />
          <span className="sr-only">Timeline</span>
          <select aria-label="Timeline" value={timeline} onChange={(e) => setTimeline(e.target.value)}>
            {(timelines.length ? timelines : [{ id: "canon", name: "Canon", parent_id: null }]).map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
        </label>
        {active !== OVERVIEW && !active.startsWith(EDIT) && (
          <button
            type="button"
            className="ghost icon"
            aria-label={showDetails ? "Hide details panel" : "Show details panel"}
            title={showDetails ? "Hide details panel" : "Show details panel"}
            onClick={toggleDetails}
          >
            {showDetails ? <PanelRightClose size={16} aria-hidden="true" /> : <PanelRightOpen size={16} aria-hidden="true" />}
          </button>
        )}
        <PageMenu items={menu} page={{ owner, name: categories?.find((c) => TYPE + c.type_id === owner)?.name ?? activeTabName ?? universe.name }} onError={setError} />
        <ThemeButton />
        <button type="button" className="ghost" onClick={leave}>
          <LogOut size={15} aria-hidden="true" /> Close universe
        </button>
      </header>

      <nav className="sidebar" aria-label="Encyclopedia">
        <div className="side-heading with-action">
          Encyclopedia
          <button type="button" className="ghost icon" aria-label="New type" title="New type" onClick={() => setNewType(newType ? null : { name: "", parent: "" })}>
            <Plus size={14} aria-hidden="true" />
          </button>
        </div>
        {!!categories?.length && (
          <input className="side-filter" aria-label="Filter entries" placeholder="Filter by name" value={filter} onChange={(e) => setFilter(e.target.value)} />
        )}
        {newType && (
          <form
            className="new-type"
            onSubmit={(e) => {
              e.preventDefault();
              submitNewType();
            }}
          >
            <input aria-label="New type name" placeholder="Type name, e.g. Factions" autoFocus value={newType.name} onChange={(e) => setNewType({ ...newType, name: e.target.value })} />
            <select aria-label="New type inherits from" value={newType.parent} onChange={(e) => setNewType({ ...newType, parent: e.target.value })}>
              <option value="">Inherits from nothing</option>
              {categories?.map((c) => (
                <option key={c.type_id} value={c.type_id}>
                  Inherits from {c.name}
                </option>
              ))}
            </select>
            <div className="row">
              <button type="button" className="ghost" onClick={() => setNewType(null)}>
                Cancel
              </button>
              <button type="submit" className="primary" aria-disabled={!newType.name.trim()}>
                Create type
              </button>
            </div>
          </form>
        )}
        {categories?.length === 0 && <p className="side-empty">No types yet</p>}
        <ul className="tree">
          {categories?.map((c) => {
            const isOpen = expanded.includes(c.type_id) || !!needle;
            const shown = visible(listOf(c.type_id) ?? []);
            if (needle && shown.length === 0) return null;
            return (
              <li key={c.type_id}>
                <button type="button" className="tree-item" data-picture={TYPE + c.type_id} data-name={c.name} aria-expanded={isOpen} onClick={() => toggle(c.type_id)}>
                  {isOpen ? <ChevronDown size={14} aria-hidden="true" /> : <ChevronRight size={14} aria-hidden="true" />}
                  <span className="grow">{c.name}</span> <span className="count">{c.count}</span>
                </button>
                {isOpen && (
                  <ul className="tree">
                    {shown.map((e) => (
                      <li key={e.id}>
                        <button
                          type="button"
                          data-picture={`entry:${e.id}`}
                          data-name={e.name}
                          className={`tree-item leaf${active === e.id ? " selected" : ""}`}
                          onClick={() => open(e)}
                        >
                          {e.name}
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </li>
            );
          })}
        </ul>
        <div className="side-heading">Tools</div>
        <ul className="tree tools" title="Coming in a later milestone">
          <li><History size={14} aria-hidden="true" /> Timeline <small>later</small></li>
          <li><MapIcon size={14} aria-hidden="true" /> Maps <small>later</small></li>
          <li><Network size={14} aria-hidden="true" /> Graph <small>later</small></li>
        </ul>
      </nav>

      <main className="centre">
        <div className="tabs" role="tablist" aria-label="Open pages">
          {[{ id: OVERVIEW, name: "Overview" }, ...tabs].map((t) => (
            <div key={t.id} className={`tab${active === t.id ? " active" : ""}`}>
              <button type="button" role="tab" aria-selected={active === t.id} onClick={() => open(t)}>
                {t.name}
              </button>
              {t.id !== OVERVIEW && (
                <button type="button" className="tab-close" aria-label={`Close ${t.name}`} onClick={() => closeTab(t.id)}>
                  <X size={13} aria-hidden="true" />
                </button>
              )}
            </div>
          ))}
        </div>
        {error && <p role="alert" className="banner">{error}</p>}
        <div
          ref={page}
          className="page"
          onScroll={(e) => {
            if (e.target === e.currentTarget && backdrop.current) backdrop.current.style.translate = `0 ${-e.currentTarget.scrollTop}px`;
          }}
        >
          {active === OVERVIEW ? (
            <Overview universe={universe} categories={categories} onOpen={openCategory} />
          ) : active.startsWith(EDIT) ? (
            <TypeEditor
              key={active}
              typeId={active.slice(EDIT.length)}
              timeline={timeline}
              types={categories ?? []}
              onChanged={(t) => typeChanged(t.id, t.name)}
              onDeleted={() => typeDeleted(active.slice(EDIT.length))}
            />
          ) : active.startsWith(TYPE) ? (
            <CategoryPage
              name={activeTabName ?? ""}
              typeId={active.slice(TYPE.length)}
              timeline={timeline}
              revision={revision}
              entries={(() => {
                const list = listOf(active.slice(TYPE.length));
                return list && visible(list);
              })()}
              onOpen={open}
              onEdit={() => editType(active.slice(TYPE.length), activeTabName ?? "")}
              onNew={() => newEntry(active.slice(TYPE.length))}
              onRestore={(id) => restoreEntry(id).then(() => {
                setEntries({});
                setRevision((r) => r + 1);
              }).catch(fail)}
            />
          ) : entry === null ? (
            <p className="empty">{activeTabName} isn't part of this timeline.</p>
          ) : entry ? (
            <EntryArticle
              ed={ed}
              timeline={timeline}
              onOpen={open}
              timelineName={timelines.find((t) => t.id === timeline)?.name ?? timeline}
              isCanon={(timelines.find((t) => t.id === timeline)?.parent_id ?? null) === null}
              onArchive={() => archiveEntry(entry.id).then(reloadEntry).catch(fail)}
              onRestore={() => restoreEntry(entry.id).then(reloadEntry).catch(fail)}
              onDelete={() => setDeleting(true)}
              onHistory={openHistory}
            />
          ) : null}
        </div>
      </main>

      {active !== OVERVIEW && !active.startsWith(EDIT) && showDetails && (
      <aside className="details" aria-label="Details">
        <div className="sheet">
        {activeCategory ? (
          <>
            <div className="side-heading">Type</div>
            <p className="side-empty">
              {activeCategory.count} {activeCategory.count === 1 ? "entry" : "entries"} in this timeline
            </p>
          </>
        ) : (
          entry && <EntryDetails ed={ed} onOpen={open} onShared={() => setEntries({})} />
        )}
        </div>
      </aside>
      )}
      {showHistory && ed.draft && (
        <EntryHistory
          ed={ed}
          now={ed.draft}
          timeline={timeline}
          timelineName={timelines.length > 1 ? (timelines.find((t) => t.id === timeline)?.name ?? timeline) : null}
          onClose={() => setShowHistory(false)}
          onRestored={(saved) => {
            setShowHistory(false);
            renamePages(saved.entry.id, saved.entry.name);
            ed.setProblems(saved.problems);
            // At once: typing on the old text would save it over the restored one.
            setEntry(saved.entry);
            reloadEntry();
          }}
        />
      )}
      {deleting && entry && (
        <DeleteDialog
          entry={entry}
          onClose={() => setDeleting(false)}
          onDeleted={() => {
            setDeleting(false);
            dropPages((t) => t.id === entry.id);
          }}
        />
      )}
    </div>
  );
}

function Overview({
  universe,
  categories,
  onOpen,
}: {
  universe: UniverseInfo;
  categories: Category[] | null;
  onOpen: (c: Category) => void;
}) {
  // A new picture can leave an old file behind; they are the author's, so they are only counted.
  const pictures = useAllPictures();
  const [unused, setUnused] = useState<UnusedFiles | null>(null);
  useEffect(() => {
    unusedFiles().then((u) => setUnused(u ?? null)).catch(() => {});
  }, [pictures]);
  const total = categories?.reduce((n, c) => n + c.count, 0) ?? 0;
  return (
    <article>
      <h1 className="title">{universe.name}</h1>
      <p className="subtitle">Universe overview</p>
      {categories?.length === 0 ? (
        <div className="empty">
          <p className="empty-title">No entity types yet</p>
          <p>
            Types are the kinds of things your world has: characters, places, factions, or whatever it needs. Defining types
            and writing entries comes next.
          </p>
        </div>
      ) : (
        categories && (
          <>
            <p>
              {total} {total === 1 ? "entry" : "entries"} across {categories.length} {categories.length === 1 ? "type" : "types"}.
            </p>
            <ul className="stat-grid">
              {categories.map((c) => (
                <li key={c.type_id}>
                  <button
                    type="button"
                    className="card-button"
                    data-picture={TYPE + c.type_id}
                    data-name={c.name}
                    aria-label={`Open ${c.name}, ${c.count} ${c.count === 1 ? "entry" : "entries"}`}
                    onClick={() => onOpen(c)}
                  >
                    <Terrain owner={TYPE + c.type_id} seed={c.type_id} zoom={110} />
                    <span className="stat">{c.count}</span>
                    <span className="muted">{c.name}</span>
                  </button>
                </li>
              ))}
            </ul>
          </>
        )
      )}
      <Backups path={universe.path} />
      <HistorySetting />
      <Export path={universe.path} />
      <p className="facts">
        Created {universe.created_at.slice(0, 10)} · Format version {universe.schema_version} ·{" "}
        <span className="path">{universe.path}</span>
        {!!unused?.count && ` · ${unused.count} unused ${unused.count === 1 ? "file" : "files"} (${(unused.bytes / 1e6).toFixed(1)} MB) in its assets folder`}
      </p>
    </article>
  );
}

function CategoryPage({
  name,
  typeId,
  timeline,
  revision,
  entries,
  onOpen,
  onEdit,
  onNew,
  onRestore,
}: {
  name: string;
  typeId: string;
  timeline: string;
  revision: number;
  entries: EntrySummary[] | undefined;
  onOpen: (e: EntrySummary) => void;
  onEdit: () => void;
  onNew: () => void;
  onRestore: (id: string) => void;
}) {
  const [archived, setArchived] = useState<EntrySummary[]>([]);
  const [showArchived, setShowArchived] = useState(false);
  useEffect(() => {
    let live = true;
    listArchived(timeline, typeId)
      .then((a) => live && setArchived(a ?? []))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [typeId, timeline, revision]);
  return (
    <article>
      <div className="title-row">
        <h1 className="title">{name}</h1>
        <span className="title-actions">
          <button type="button" className="primary" onClick={onNew}>
            <Plus size={14} aria-hidden="true" /> New entry
          </button>
          <button type="button" className="ghost" onClick={onEdit}>
            <Pencil size={14} aria-hidden="true" /> Edit type
          </button>
        </span>
      </div>
      <p className="subtitle">{entries ? `${entries.length} ${entries.length === 1 ? "entry" : "entries"}` : "Loading…"}</p>
      {entries?.length === 0 && <p className="muted">No entries of this type in this timeline yet.</p>}
      <ul className="entry-list">
        {entries?.map((e) => (
          <li key={e.id}>
            <button type="button" className="card-button" data-picture={`entry:${e.id}`} data-name={e.name} onClick={() => onOpen(e)}>
              <Terrain owner={`entry:${e.id}`} seed={e.id} zoom={85} />
              <span className="entry-name">{e.name}</span>
              <span className="muted">{e.summary || "No summary yet"}</span>
            </button>
          </li>
        ))}
      </ul>
      {archived.length > 0 && (
        <section className="archived">
          <button type="button" className="tree-item" aria-expanded={showArchived} onClick={() => setShowArchived(!showArchived)}>
            {showArchived ? <ChevronDown size={14} aria-hidden="true" /> : <ChevronRight size={14} aria-hidden="true" />}
            Archived ({archived.length})
          </button>
          {showArchived && (
            <ul className="entry-list">
              {archived.map((e) => (
                <li key={e.id} className="archived-row">
                  <button type="button" className="card-button" data-archived data-picture={`entry:${e.id}`} data-name={e.name} onClick={() => onOpen(e)}>
                    <Terrain owner={`entry:${e.id}`} seed={e.id} zoom={85} />
                    <span className="entry-name">{e.name}</span>
                    <span className="muted">Archived · open to restore or delete permanently</span>
                  </button>
                  <button type="button" className="ghost" aria-label={`Restore ${e.name}`} onClick={() => onRestore(e.id)}>
                    <RotateCcw size={14} aria-hidden="true" /> Restore
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
    </article>
  );
}

