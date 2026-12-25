import { TriangleAlert, Archive, Clock, ArrowLeft, ArrowRight, BookOpen, Calculator, Check, ChevronDown, ChevronRight, Copy, Crosshair, FileClock, Keyboard, History, Lock, LogOut, Menu, Trash2, Waypoints, Map as MapIcon, Network, Paperclip, PanelRightClose, PanelRightOpen, Pencil, Plus, Quote, Redo2, RotateCcw, Search, SquareChevronRight, SunMoon, Undo2, X, FolderPlus, ListTree, TableOfContents, ZoomIn } from "lucide-react";
import { type RefObject, useEffect, useRef, useState, useCallback, useLayoutEffect, useSyncExternalStore } from "react";
import { createPortal, flushSync } from "react-dom";
import {
  asOf,
  archiveEntry,
  beforeClose,
  cancelClose,
  type Category,
  changes,
  createEntry,
  createType,
  deleteRelationshipType,
  explainCalculation,
  type Entry,
  type EntrySummary,
  errorMessage,
  type Filing,
  filingNow,
  finishClose,
  getEntry,
  holdClose,
  listFolders,
  moveToFolder,
  nothingOpen,
  listCategories,
  listArchived,
  listEntries,
  listTimelines,
  type RelationshipType,
  relationshipTypes,
  restoreEntry,
  type TimelineInfo,
  type UniverseInfo,
  undoFiling,
  viewDate,
  type ViewDate,
  viewDateOf,
} from "./api";
import Attachments, { FILE, type FileActions, useTaking } from "./Attachments";
import Backups from "./Backups";
import Chronology, { MOMENT } from "./Chronology";
import { type Command, Palette, ShortcutsDialog } from "./Commands";
import { type ContentsActions, LINE } from "./Contents";
import Crumbs from "./Crumbs";
import EntryFiles from "./EntryFiles";
import Export from "./Export";
import { useFiles } from "./files";
import FolderTree, { type FolderActions } from "./Folders";
import { boxOf, WRITTEN, type Written } from "./Notes";
import KindEditor from "./KindEditor";
import Relationships, { type RelationshipActions } from "./Relationships";
import EntryHistory, { HistorySetting } from "./History";
import { DeleteDialog, EntryArticle, EntryBox, EntryDetails, jumpTo, parse, RESULT, useEntryEditor } from "./EntryEditor";
import { SIDE, type SidesMenu, type Tied } from "./Sides";
import { type EntryView, Facts, useEntryView, ViewSwitch } from "./EntryViews";
import { backgroundOf, type MenuItem, PageMenu, type Target, useFirst, usePicture } from "./pictures";
import { SAVED_VIEW, useSavedViews } from "./SavedViews";
import SearchDialog from "./Search";
import { type CommandId, keysOf, useShortcuts } from "./shortcuts";
import Tabs, { UnappliedDialog } from "./Tabs";
import Terrain from "./Terrain";
import UniverseName from "./UniverseName";
import { useTheme } from "./theme";
import ThemeButton from "./ThemeButton";
import Ties, { FIRST_VIEW, TIE, type TiesActions } from "./Ties";
import TypeEditor, { FIELD, type FieldMenu, type Keep, newKeep } from "./TypeEditor";
import { useMedia } from "./media";
import UnusedFiles from "./UnusedFiles";
import { PLACED } from "./PlacedPicture";
import type { Placing } from "./placing";
import { useUndo } from "./undo";
import { AllOfTime, AskDate, Band, leaving, Perhaps, useAsOf } from "./AsOf";
import type { DatePlace } from "./bindings/DatePlace";
import { keepFocus } from "./dialog";
import { named } from "./shown";
import { T } from "./texts";

/** `of`: on a chart of ties, the name of its entry. */
type Tab = { id: string; name: string; of?: string };
const OVERVIEW = "overview";
/** Category pages share the tab strip with articles; their ids carry this prefix (entity ids never do). */
const TYPE = "type:";
/** A type's editor tab. */
const EDIT = "edit:";
/** A kind of relationship's tab; with no id behind it, a new one. */
const KIND = "kind:";
/** The chart of an entry's ties. */
const TIES = "ties:";
const isTies = (page: string) => page.startsWith(TIES);
/** What the details panel covers at the right, with some air, in pixels: its 306 less the space at its left, and 24. */
const BESIDE = 311;
/** Editors take the whole width: no details panel, a lower map. */
const isEditor = (page: string) => page.startsWith(EDIT) || page.startsWith(KIND);

/** The open universe (direction C): sidebar by category, tabbed articles, details panel; types are edited in their own tab. */
export default function Workspace({ universe, onClose }: { universe: UniverseInfo; onClose: () => unknown }) {
  const [timelines, setTimelines] = useState<TimelineInfo[]>([]);
  const [timeline, setTimeline] = useState("canon");
  const [categories, setCategories] = useState<Category[] | null>(null);
  const [kinds, setKinds] = useState<RelationshipType[]>([]);
  // Bumped after a type change so the sidebar and cached entry lists reload.
  const [revised, setRevision] = useState(0);
  const past = useAsOf();
  const turn = useSyncExternalStore(asOf.subscribe, asOf.turn);
  // Another date changes what every page and list shows, as a change to a type does.
  const revision = revised + turn;
  // It isn't remembered: whoever opens the universe again sees all of time.
  useEffect(() => asOf.leave, []);
  const [newType, setNewType] = useState<{ name: string; parent: string } | null>(null);
  const [expanded, setExpanded] = useState<string[]>([]);
  const [entries, setEntries] = useState<Record<string, EntrySummary[]>>({});
  const [filter, setFilter] = useState("");
  const [searching, setSearching] = useState(false);
  // Types until the universe has its first folder, then the view used last, remembered per universe.
  const VIEW = `sws.sidebar.${universe.id}`;
  const [picked, setPicked] = useState<"folders" | "types" | null>(null);
  const view = picked ?? (localStorage.getItem(VIEW) === "folders" ? "folders" : "types");
  const setView = (to: "folders" | "types") => {
    localStorage.setItem(VIEW, to);
    setPicked(to);
  };
  useEffect(() => {
    let live = true;
    listFolders("canon")
      .then((f) => live && setPicked((p) => p ?? (f?.folders.length && localStorage.getItem(VIEW) !== "types" ? "folders" : "types")))
      .catch(() => live && setPicked((p) => p ?? "types"));
    return () => {
      live = false;
    };
  }, [universe.id]);
  const folderActions = useRef<FolderActions>(null);
  /** The entry whose row in the list by type gets the focus once it is there. */
  const [shownByType, setShownByType] = useState<string | null>(null);
  const [dialog, setDialog] = useState<"palette" | "shortcuts" | null>(null);
  const shortcuts = useShortcuts();
  /** What was just undone or redone, for a few seconds. */
  const [notice, setNotice] = useState<{ text: string; at: number; undo?: boolean; filed?: number; /** What Undo does, if it isn't the open entry's or the folders' undo. */ run?: () => void } | null>(null);
  const say = (text: string, undo?: boolean) => setNotice({ text, at: Date.now(), undo });
  /** An offer to undo is only good while what it speaks of is the last change. */
  const stale = () => setNotice((n) => (n?.undo && n.filed === undefined && !n.run ? null : n));
  /** The last change to the folders (or, `undone`, its undoing), good while nothing was written since (`at`). */
  const [filed, setFiled] = useState<{ filing: Filing; text: string; at: number; undone?: boolean } | null>(null);
  // Followed only while something depends on it, so that writing renders nothing anew otherwise.
  const began = useSyncExternalStore(changes.subscribe, () => (filed || notice?.filed !== undefined ? changes.began() : 0));
  const onFiled = (filing: Filing, text: string, at: number) => {
    setFiled({ filing, text, at });
    setNotice({ text, at: Date.now(), undo: true, filed: at });
  };
  const lineActions = useRef<RelationshipActions>(null);
  const sidesMenu = useRef<SidesMenu>(null);
  useEffect(() => {
    if (!notice) return;
    // Longer with a button to reach.
    const timer = setTimeout(() => setNotice(null), notice.undo ? 10000 : 5000);
    return () => clearTimeout(timer);
  }, [notice]);
  const onUnchanged = (at: number) => {
    setFiled((f) => (f && f.at === at - 1 ? { ...f, at } : f));
    setNotice((n) => (n?.filed === at - 1 ? { ...n, filed: at } : n));
  };
  const [tabs, setTabs] = useState<Tab[]>([]);
  // Browser-style history of pages visited; the current page is history[pos].
  const [history, setHistory] = useState<Tab[]>([{ id: OVERVIEW, name: T.workspace.overview }]);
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
  const [entryView, setEntryView] = useEntryView();
  const contents = useRef<ContentsActions>(null);
  // Narrow windows: the details go under the article, and narrower still the sidebar becomes a drawer.
  const narrow = useMedia("(max-width: 999px)");
  const slim = useMedia("(max-width: 759px)");
  const [drawerWanted, setDrawer] = useState(false);
  const drawer = slim && drawerWanted;
  const sidebarRef = useRef<HTMLElement>(null);
  const menuButton = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    // What opened the drawer may have put the focus in it already.
    if (drawer && !sidebarRef.current?.contains(document.activeElement)) sidebarRef.current?.querySelector<HTMLElement>("button, input")?.focus();
  }, [drawer]);
  useEffect(() => {
    if (!slim) setDrawer(false);
  }, [slim]);
  // The details panel is moved, not made anew, when the window's width puts it elsewhere: what is half typed
  // in it stays. A move takes the focus, so it is given back.
  const [holder] = useState(() => Object.assign(document.createElement("div"), { className: "holder" }));
  const hold = useCallback((slot: HTMLElement | null) => void slot?.appendChild(holder), [holder]);
  // The same for the fact box: in the panel, or over the text where the panel is under it.
  const [boxHolder] = useState(() => Object.assign(document.createElement("div"), { className: "holder" }));
  const holdBox = useCallback((slot: HTMLElement | null) => void slot?.appendChild(boxHolder), [boxHolder]);
  const held = [holder, boxHolder].some((h) => h.contains(document.activeElement)) ? (document.activeElement as HTMLElement) : null;
  useLayoutEffect(() => held?.focus(), [narrow]);
  const shutDrawer = () => {
    setDrawer(false);
    menuButton.current?.focus();
  };
  /** What each open page's editor holds unsaved, until it is applied, discarded or the page is closed. */
  const keeps = useRef(new Map<string, Keep>());
  const keepOf = (page: string) => keeps.current.get(page) ?? keeps.current.set(page, newKeep()).get(page)!;

  useEffect(() => {
    listTimelines().then(setTimelines).catch(fail);
  }, [universe.id]);

  const counted = useRef(timeline);
  // Everything shown is resolved in the selected timeline, so a switch reloads it all; a late answer for
  // the previous timeline is dropped.
  useEffect(() => {
    let live = true;
    if (counted.current !== timeline) setCategories(null);
    counted.current = timeline;
    setError(null);
    listCategories(timeline)
      .then((c) => live && setCategories(c))
      .catch(fail);
    return () => {
      live = false;
    };
  }, [universe.id, timeline, revision]);

  useEffect(() => {
    let live = true;
    relationshipTypes()
      .then((k) => live && setKinds(k ?? []))
      // Only after the kinds: which of them a view leaves out is worked out from both.
      .then(() => (live ? saved.load() : undefined))
      .catch(fail);
    return () => {
      live = false;
    };
  }, [universe.id, revision]);

  // Entry lists are cached per timeline and type; `loading` stops a list being asked for twice.
  const needle = filter.trim().toLowerCase();
  const wanted = needle && view === "types" ? (categories ?? []).map((c) => c.type_id) : expanded;
  const loading = useRef(new Set<string>());
  const listOf = (typeId: string) => entries[`${timeline}|${turn}|${typeId}`] ?? /* until the answer is in */ entries[`${timeline}|${turn - 1}|${typeId}`];
  useEffect(() => {
    for (const typeId of wanted) {
      const key = `${timeline}|${turn}|${typeId}`;
      if (entries[key] || loading.current.has(key)) continue;
      loading.current.add(key);
      listEntries(timeline, typeId)
        .then((list) => setEntries((e) => ({ ...e, [key]: list })))
        .catch(fail)
        .finally(() => loading.current.delete(key));
    }
  }, [wanted.join("|"), entries, timeline, turn]);

  useEffect(() => {
    if (editOnLoad.current !== active) editOnLoad.current = null;
    // At another date the page stays where it is until its new state is here.
    if (loaded.current !== `${timeline}|${active}`) setEntry(undefined);
    loaded.current = `${timeline}|${active}`;
    setError(null);
    if (onEntry.current?.id !== active) onEntry.current = null;
    if (active === OVERVIEW || active.includes(":")) return;
    let live = true;
    // What the page being left still has to save comes first: this page may list it under Linked from.
    ed.flush()
      .then(() => files.load(timeline, active))
      .then((e) => live && setEntry(e))
      .catch(fail);
    return () => {
      live = false;
    };
  }, [active, timeline, turn]);

  const loaded = useRef("");
  const renamePages = (id: string, name: string) => {
    const rename = (t: Tab) => (t.id === id ? { ...t, name } : t.id === TIES + id ? { ...t, name: T.ties.of(named(name)), of: name } : t);
    setTabs((t) => t.map(rename));
    setHistory((h) => h.map(rename));
  };
  const text = useEntryEditor(entry, timeline, (saved) => {
    renamePages(saved.id, saved.name);
    setEntries({});
  }, say);
  const files = useFiles({
    writing: stale,
    away: (id, words) => shownNow.current !== `${timeline}|${id}` && say(words),
    flush: text.flush,
  });
  /** The open entry's editor, which counts its pictures and files among what is saved. */
  const ed = { ...text, setEditing: (on: boolean) => (on && asOf.now() ? writing(() => latest.current.setEditing(true)) : text.setEditing(on)), status: files.status(active, text.status), saveError: text.saveError ?? files.of(active).problem };
  const fileActions = useRef<FileActions>(null);
  /** The article's text, as far as its pictures go. */
  const placing = useRef<Placing>(null);
  const fieldActions = useRef<FieldMenu>(null);
  useEffect(() => stale(), [active, timeline]);
  useEffect(() => {
    setFiled(null);
    setNotice((n) => (n?.filed === undefined ? n : null));
  }, [timeline]);
  useEffect(() => {
    if (ed.status === "saving") stale();
    if (ed.status === "saved" && !ed.saveError) told.current = "";
  }, [ed.status]);
  /** What closing was held up for once already; the next time it goes ahead. */
  const told = useRef("");
  const latest = useRef(ed);
  latest.current = ed;
  /** What isn't saved, if anything: the author is told of it once. */
  const leftIn = () => [...new Set([...latest.current.unsavedIn(), ...files.unsavedIn()].map(named))];
  const left = () => (leftIn().length ? `${leftIn().join(", ")} ${files.problems()}` : "");
  // Closing the window waits for the waiting save (see onCloseRequest). Files can take a while, in which more is
  // typed: that is saved too. Three times at most, as a refused save would never end.
  const saveAll = async () => {
    if (files.busy()) say(T.files.closing);
    for (let i = 0; i < 3; i++) {
      await latest.current.flush();
      await files.settled();
      if (!left()) return;
    }
  };
  beforeClose.save = saveAll;
  useEffect(() => () => {
    Object.assign(beforeClose, nothingOpen);
  }, []);
  // A newly created entry opens in edit mode once it has loaded.
  const editOnLoad = useRef<string | null>(null);
  useEffect(() => {
    if (entry && entry.id === editOnLoad.current) {
      editOnLoad.current = null;
      if (!entry.archived) ed.setEditing(true);
    }
  }, [entry]);
  /** What to do on an entry's page once it is there. */
  const onEntry = useRef<{ id: string; run: () => void } | null>(null);
  useEffect(() => {
    const next = onEntry.current;
    if (!next || ed.draft?.id !== next.id) return;
    onEntry.current = null;
    next.run();
  }, [ed.draft]);
  /** At a date a page can only be read: this goes back to all of time, and on once the page is whole again. */
  const writing = (run: () => void, id = active) => {
    if (!asOf.now()) return run();
    onEntry.current = { id, run: () => void setTimeout(run) };
    asOf.leave();
  };
  const [askingDate, setAskingDate] = useState(false);
  /** Shows the world at a date, once everything is saved. */
  const lookAt = async (next: ViewDate) => {
    latest.current.setEditing(false);
    await saveAll();
    if (left()) return say(T.asOf.unsaved(leftIn()));
    // Types and kinds are for all of time.
    if (active.startsWith(EDIT)) open({ id: TYPE + active.slice(EDIT.length), name: categories?.find((c) => EDIT + c.type_id === active)?.name ?? "" });
    else if (isEditor(active)) open(overview);
    asOf.enter(next);
    setOpened(T.asOf.world(next.words));
  };
  const lookFrom = (place: Omit<DatePlace, "timeline">) => void viewDateOf({ ...place, timeline }).then(lookAt).catch((err) => say(errorMessage(err)));
  const backToNow = () => {
    asOf.leave();
    setOpened(T.asOf.backSaid);
    toPage();
  };
  useEffect(() => {
    if (isEditor(active)) asOf.leave();
  }, [active]);
  const [deleting, setDeleting] = useState(false);
  /** The universe's name is being written on the overview. */
  const [renaming, setRenaming] = useState(false);
  const renameNext = useRef(false);
  useEffect(() => {
    setRenaming(renameNext.current);
    renameNext.current = false;
  }, [active]);
  const [showHistory, setShowHistory] = useState(false);
  /** What was typed last is saved first, so it is in the history too. */
  const historyOf = (id: string): void => {
    if (asOf.now()) return writing(() => laterHistory.current(id), id);
    ed.setEditing(false);
    void ed.flush().then(() => files.save(id)).then(() => setShowHistory(true));
  };
  const laterHistory = useRef(historyOf);
  laterHistory.current = historyOf;
  const openHistory = () => historyOf(active);
  const reloadEntry = () => {
    stale();
    setEntries({});
    setRevision((r) => r + 1);
    // The answer can come when another page is open, also to a caller that still holds the old one.
    files.load(timeline, active)
      .then((e) => shownNow.current === `${timeline}|${active}` && !e?.then === !asOf.now() && setEntry(e))
      .catch(fail);
  };

  const step = useUndo();
  /** Whether undo (1) or redo (-1) is the folders' turn: what was done with them was the last thing done. */
  const foldersNext = (by: 1 | -1) => !!filed && filed.at === changes.began() && (by > 0) !== !!filed.undone && !ed.unsaved();
  const undoFolders = () => {
    if (!filed || filed.at !== changes.began()) return;
    const { filing, text, undone } = filed;
    setFiled(null);
    setNotice(null);
    const answer = undoFiling(filing);
    const at = changes.began();
    answer
      .then((back) => {
        setFiled({ filing: back, text, at, undone: !undone });
        say(undone ? T.folders.redone(text) : T.folders.undone(text));
      })
      .catch(fail);
  };
  /** Undoes (1) or redoes (-1) the last saved change to the open entry. */
  const undo = async (by: 1 | -1) => {
    if (filingNow()) return;
    if (foldersNext(by)) return undoFolders();
    if (!entry) return;
    asOf.leave();
    const id = entry.id;
    const words = by > 0 ? T.workspace.undo : T.workspace.redo;
    // Which change it would take back, and whether that file is in yet, nobody could tell.
    if (files.coming(id).length) return say(T.files.stillStoring);
    try {
      await ed.flush();
      await files.save(id);
      if (ed.unsaved() || files.pending(id)) return setError(words.unsaved);
      const done = await files.alone(async () => {
        const now = await getEntry(timeline, id);
        const done = now && (await step(timeline, now, by, !now.own_version));
        if (done && done !== "elsewhere") {
          files.put(id, done.saved.entry.attachments ?? []);
          files.gone(id, done.saved.files_gone);
        }
        return now ? done : undefined;
      });
      if (done === undefined) return;
      if (done === "elsewhere") return say(words.elsewhere);
      if (!done) return say(words.nothing);
      renamePages(id, done.saved.entry.name);
      const typing = shownNow.current === `${timeline}|${id}` && ed.unsaved();
      // What could not come back is told on the page: "Undone" beside it would be wrong.
      const left = done.saved.worked_out_now;
      if (typing || left?.length || !done.saved.files_gone?.length) say(typing ? words.kept : left?.length ? T.history.workedOut(left.join(", ")) : words.done(done.changes.join(", ")));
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
  /** A page's tab, if it has none. One chart takes the place of the other, or every step would leave a tab. */
  const showTab = (page: Tab) =>
    page.id !== OVERVIEW && setTabs((t) => (t.some((x) => x.id === page.id) ? t : isTies(page.id) && isTies(active) ? t.map((x) => (x.id === active ? page : x)) : [...t, page]));
  const open = (e: Tab) => {
    const page: Tab = { id: e.id, name: e.name, of: e.of };
    // Choosing from the drawer closes it, and the page gets the focus.
    if (drawer) {
      setDrawer(false);
      toPage();
    }
    showTab(page);
    if (page.id === active) return;
    setHistory((h) => [...h.slice(0, pos + 1), page]);
    setPos(pos + 1);
  };
  const [tiesView, setTiesView] = useState(FIRST_VIEW);
  const tiesActions = useRef<TiesActions>(null);
  const openTies = (e: { id: string; name: string }) => open({ id: TIES + e.id, name: T.ties.of(named(e.name)), of: e.name });
  /** Opens an entry and goes on there. */
  const openAnd = (e: { id: string; name: string }, run: () => void) => {
    if (entry && e.id === entry.id && e.id === active) return writing(run);
    asOf.leave();
    onEntry.current = { id: e.id, run };
    open(e);
  };
  /** The entry whose chart is open. */
  const tiesOf = isTies(active) ? { id: active.slice(TIES.length), name: history[pos].of ?? "" } : null;
  const showTies = () => {
    if (tiesOf) open(history[pos]);
    else if (active === OVERVIEW || active.includes(":")) say(T.ties.openFirst);
    else openTies(history[pos]);
  };
  const saved = useSavedViews({
    kinds,
    view: tiesView,
    onView: setTiesView,
    shown: isTies(active),
    onShow: showTies,
    onSay: (text, run) => setNotice({ text, at: Date.now(), undo: !!run, run }),
    onError: fail,
  });
  const openCategory = (c: Category) => {
    setExpanded((x) => (x.includes(c.type_id) ? x : [...x, c.type_id]));
    open({ id: TYPE + c.type_id, name: c.name });
  };
  const overview = { id: OVERVIEW, name: T.workspace.overview };
  /** Tabs with changes not applied, asked about before they are dropped; `leaving`: with the universe. */
  const [asking, setAsking] = useState<{ ids: string[]; leaving?: boolean } | null>(null);
  const unapplied = (id: string) => {
    const keep = keeps.current.get(id);
    return !!(keep?.fields || keep?.kind);
  };
  /** Closes what has nothing to lose; the rest stay, the first of them opened, and are asked about. */
  const closeTabs = (ids: string[]) => {
    const held = ids.filter(unapplied);
    const first = tabs.find((t) => t.id === held[0]);
    drop(ids.filter((id) => !held.includes(id)), first);
    if (first) setAsking({ ids: held });
    return !first;
  };
  /** `then`: the page to open, whether or not the open one goes. */
  const drop = (ids: string[], then?: Tab) => {
    const stays = (t: Tab) => !ids.includes(t.id);
    for (const id of ids) keeps.current.delete(id);
    setTabs((t) => t.filter(stays));
    if (then) return open(then);
    if (!ids.includes(active)) return;
    // As browsers do: the nearest one to the right that stays, else to the left.
    const row = [overview, ...tabs];
    const at = row.findIndex((t) => t.id === active);
    open(row.slice(at + 1).find(stays) ?? row.slice(0, at).reverse().find(stays)!);
  };
  const closeTab = (id: string) => closeTabs([id]);
  /** What each entry last shown said about being archived, for its tab's menu. */
  const wasArchived = useRef(new Map<string, boolean>());
  if (entry) wasArchived.current.set(entry.id, entry.archived);
  const editType = (typeId: string, name: string, field?: string) => {
    if (field) keepOf(EDIT + typeId).selected = field;
    open({ id: EDIT + typeId, name: T.workspace.editNamed(name) });
  };
  const typeChanged = (typeId: string, name: string) => {
    setEntries({});
    setRevision((r) => r + 1);
    const rename = (t: Tab) =>
      t.id === TYPE + typeId ? { ...t, name } : t.id === EDIT + typeId ? { ...t, name: T.workspace.editNamed(name) } : t;
    setTabs((t) => t.map(rename));
    setHistory((h) => h.map(rename));
  };
  /** Closes pages that no longer exist and drops them from history, so Back can't return to them. */
  const dropPages = (gone: (t: Tab) => boolean) => {
    for (const t of tabs) if (gone(t)) keeps.current.delete(t.id);
    setTabs((t) => t.filter((x) => !gone(x)));
    const kept = history.filter((x, i) => i === 0 || !gone(x));
    setHistory([...kept, ...(kept[kept.length - 1].id === OVERVIEW ? [] : [{ id: OVERVIEW, name: T.workspace.overview }])]);
    setPos(kept[kept.length - 1].id === OVERVIEW ? kept.length - 1 : kept.length);
    setEntries({});
    setRevision((r) => r + 1);
  };
  const typeDeleted = (typeId: string) => dropPages((t) => t.id === TYPE + typeId || t.id === EDIT + typeId);
  const askNewType = () => {
    setNewType((t) => t ?? { name: "", parent: "" });
    setView("types");
    if (slim) setDrawer(true);
  };
  const openKind = (id: string, name: string) => open({ id: KIND + id, name: id ? T.workspace.editNamed(name) : T.kinds.newKind });
  /** Counts the drafts put on the new kind's page from outside, which it must read anew. */
  const [similar, setSimilar] = useState(0);
  const makeSimilar = (like: RelationshipType) => {
    // One new kind at a time: what is typed there is not thrown away.
    if (unapplied(KIND)) say(T.kinds.finishFirst);
    else {
      keepOf(KIND).kind = { ...like, id: "", key: "", used: 0, name: T.kinds.similarName(like.name), fields: like.fields.map((f) => ({ ...f, id: crypto.randomUUID() })) };
      setSimilar((n) => n + 1);
    }
    openKind("", "");
  };
  /** A new kind's page becomes that kind's once it is saved. */
  const kindSaved = (saved: RelationshipType) => {
    const id = KIND + saved.id;
    keeps.current.delete(KIND);
    const rename = (t: Tab) => (t.id === active || t.id === id ? { id, name: T.workspace.editNamed(saved.name) } : t);
    setTabs((t) => t.map(rename));
    setHistory((h) => h.map(rename));
    setRevision((r) => r + 1);
  };
  const kindDeleted = (id: string) => {
    const gone = KIND + id;
    keeps.current.delete(gone);
    // What had the focus is going away.
    newKindButton.current?.focus();
    if (active === gone) return dropPages((t) => t.id === gone);
    // Another page is open: it stays, and only the kind's own page goes.
    setTabs((t) => t.filter((x) => x.id !== gone));
    setHistory(history.filter((x) => x.id !== gone));
    setPos(pos - history.slice(0, pos).filter((x) => x.id === gone).length);
    setRevision((r) => r + 1);
  };
  const newEntry = (typeId: string, folder?: string) =>
    createEntry(typeId, timeline, T.common.untitled)
      .then(async (e) => {
        // Where it can't be put, it is still made and opened.
        // Said in the toast: opening the new entry clears the banner.
        if (folder) await moveToFolder([e.id], [], folder).catch((err) => say(errorMessage(err)));
        editOnLoad.current = e.id;
        setEntries({});
        setRevision((r) => r + 1);
        open(e);
      })
      .catch(fail);
  /** One after another; what fails is said and stays picked, and the rest goes on. */
  const archiveAll = async (ids: string[]) => {
    // What is being written in one of them is finished and saved first.
    if (ids.includes(active) && ed.editing) {
      ed.setEditing(false);
      await ed.flush();
    }
    let archived = 0;
    let failure = "";
    for (const id of ids)
      await archiveEntry(id).then(
        () => archived++,
        (err) => (failure ||= errorMessage(err)),
      );
    if (failure) say(T.folders.archivedSome(archived, ids.length, failure));
    if (ids.includes(active)) return reloadEntry();
    setEntries({});
    setRevision((r) => r + 1);
  };
  const newTypeButton = useRef<HTMLButtonElement>(null);
  const newKindButton = useRef<HTMLButtonElement>(null);
  const cancelNewType = () => {
    setNewType(null);
    newTypeButton.current?.focus();
  };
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
  const showByType = (id: string) =>
    getEntry(timeline, id)
      .then((e) => {
        if (!e) return;
        setView("types");
        setFilter("");
        setExpanded((x) => (x.includes(e.type_id) ? x : [...x, e.type_id]));
        setShownByType(id);
      })
      .catch(fail);
  useEffect(() => {
    const row = shownByType && sidebarRef.current?.querySelector<HTMLElement>(`[data-picture="entry:${shownByType}"]`);
    if (!row) return;
    row.focus();
    setShownByType(null);
  }, [shownByType, entries, expanded, view]);
  const matches = (e: EntrySummary) => [e.name, ...e.aliases].some((n) => n.toLowerCase().includes(needle));
  const visible = (list: EntrySummary[]) => (needle ? list.filter(matches) : list);
  /** Back and forward reopen a page's tab if it was closed since. */
  const go = (step: number) => {
    const to = pos + step;
    if (to < 0 || to >= history.length || document.querySelector("[aria-modal]")) return;
    const page = history[to];
    showTab(page);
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
  }, [active]);
  const holding = useTaking(page, ed.editing && entry?.id === active ? (list, e) => inArticle(() => files.add(active, list, placing.current?.expect(e, list))) : null, (e) => placing.current?.hold(e));
  const toPage = () => page.current?.focus({ preventScroll: true });
  // When what had the focus is gone (a card, a closed page, a button, the last entry), the page gets it.
  useEffect(() => {
    if (document.activeElement === document.body && !document.querySelector("[aria-modal]")) toPage();
  }, [active, ed.draft, ed.editing, tabs.length, showDetails, entryView, saved.list]);
  /** The page just opened, said aloud unless the focus went there, which says it too. */
  const [opened, setOpened] = useState("");
  useEffect(() => setOpened(document.activeElement === page.current ? "" : T.workspace.shown(named(history[pos].name))), [active]);
  /** Counts pages opened from the search, which go to the page rather than back to the search button. */
  const [found, setFound] = useState(0);
  useEffect(() => {
    if (found) toPage();
  }, [found]);
  /** Leaving the text would lose a change that is only in its editor. */
  const leaveTextFor = (to: EntryView) => {
    if (ed.saveError === T.body.cannotWrite) return say(T.entry.notSaved(ed.saveError)), false;
    setEntryView(to);
    return true;
  };
  /** From the keys or a menu the author may be far down the page, where the other view has nothing to show. */
  const turnView = () => {
    const to = entryView === "facts" ? "article" : "facts";
    if (!leaveTextFor(to)) return;
    if (page.current) page.current.scrollTop = 0;
    setOpened(T.views[to]);
  };
  /** Pictures and files stand in the article only. */
  const inArticle = (run: () => void) => {
    flushSync(() => setEntryView("article"));
    run();
  };
  const activeTabName = tabs.find((t) => t.id === active)?.name;
  const owner = active === OVERVIEW ? "universe" : active.includes(":") ? active.replace(EDIT, TYPE) : `entry:${active}`;
  /** An entry's type and those above it, the nearest first. */
  const typesAbove = (type?: string | null) => {
    const found: Category[] = [];
    for (let t = categories?.find((c) => c.type_id === type); t && !found.includes(t); t = categories?.find((c) => c.type_id === t!.parent_type_id)) found.push(t);
    return found;
  };
  /** The same for an entry somewhere on screen, if its type is known. */
  const typesOf = (at: Target) => {
    const id = at.owner.replace(/^entry:/, "");
    const type = entry?.id === id ? entry.type_id : categories?.find((c) => listOf(c.type_id)?.some((e) => e.id === id))?.type_id;
    return type && categories ? typesAbove(type) : undefined;
  };
  const isEntry = owner.startsWith("entry:");
  const pictureActions = useRef<(() => MenuItem[]) | null>(null);
  const paneled = active !== OVERVIEW && !isEditor(active) && !isTies(active);
  // Whose picture the top of the page shows, the first that has one. An entry never shows its type's picture there, only its background.
  const behind = [backgroundOf(owner), ...(isEntry ? typesAbove(entry?.type_id).map((t) => backgroundOf(TYPE + t.type_id)) : []), owner];
  const top = {
    owner: useFirst(behind) ?? behind[0],
    seed: active === OVERVIEW ? universe.id : active.replace(/^(type|edit|kind|ties):/, ""),
    zoom: active === OVERVIEW ? 150 : active.includes(":") && !isTies(active) ? 170 : 250,
    beside: paneled && showDetails && !narrow ? BESIDE : 0,
  };
  /** Until the entry and its types are here the last page's stays, or a map would flash up before the type's background. */
  const shownTop = useRef(top);
  const here = !isEntry || entry === null || (entry?.id === active && !!categories);
  if (here) shownTop.current = top;
  const [theme, toggleTheme] = useTheme();
  /** What is being left, from the first click until it is done or called off; a close of the window goes before one of the universe. */
  const goal = useRef<"universe" | "window" | null>(null);
  const stay = () => {
    if (goal.current === "window") void cancelClose();
    goal.current = null;
  };
  /** Asks about type and kind changes that would go with the universe. False if there are none. */
  const ask = useRef<() => boolean>(() => false);
  ask.current = () => {
    const held = tabs.filter((t) => unapplied(t.id));
    if (!held.length) return false;
    if (goal.current === "window") void holdClose();
    open(held[0]);
    setAsking({ ids: held.map((t) => t.id), leaving: true });
    return true;
  };
  /** Saves, then closes, unless something was refused or not applied meanwhile. */
  const goOn = async () => {
    try {
      const saved = saveAll();
      // A plain save that hangs must not keep the window open; the core knows of files, which take longer.
      if (goal.current !== "window" || files.busy()) await saved;
      else if (await Promise.race([saved.then(() => false), new Promise((r) => setTimeout(() => r(true), 4000))])) return await finishClose();
      const why = left();
      // The page says what was refused; closing again goes ahead without it.
      if (why && why !== told.current) {
        told.current = why;
        say(T.workspace.notAllSaved(leftIn()));
        return stay();
      }
      if (ask.current()) return;
      if (goal.current === "universe") await onClose();
      // Also if the window was to be closed while the universe was.
      if ((goal.current as string) === "window") return await finishClose();
      goal.current = null;
    } catch {
      stay();
    }
  };
  const leave = (to: "universe" | "window") => {
    const under = goal.current;
    if (under === to || under === "window") return;
    goal.current = to;
    if (to === "window" && (under || files.busy())) void holdClose();
    if (!under && !ask.current()) void goOn();
  };
  beforeClose.close = () => leave("window");
  // While the question is open the author may be away for long: only a page that hangs is closed by the core.
  useEffect(() => {
    if (!asking?.leaving) return;
    const alive = setInterval(() => goal.current === "window" && void holdClose(), 60_000);
    return () => clearInterval(alive);
  }, [asking]);
  const keepOn = () => {
    setAsking(null);
    if (asking!.leaving) stay();
  };
  const discard = () => {
    const { ids, leaving } = asking!;
    setAsking(null);
    if (!leaving) return drop(ids);
    ids.forEach((id) => keeps.current.delete(id));
    void goOn();
  };
  /** A page's thing, as the question names it. */
  const thingName = (id: string) =>
    categories?.find((c) => EDIT + c.type_id === id)?.name ?? kinds.find((k) => KIND + k.id === id)?.name ?? (id === KIND ? T.kinds.newKind : (tabs.find((t) => t.id === id)?.name ?? ""));

  const typeHere = active.startsWith(TYPE) ? active.slice(TYPE.length) : active.startsWith(EDIT) ? active.slice(EDIT.length) : entry?.type_id;
  const icon = { size: 15, "aria-hidden": true } as const;
  /** Everything that can be done where the author is: the list of commands, and what the shortcuts run. */
  const commands = (): Command[] => {
    const here = !!entry && entry.id === active;
    const reload = (change: Promise<unknown>) => void change.then(reloadEntry).catch(fail);
    const types = [...(categories ?? [])].sort((a, b) => Number(b.type_id === typeHere) - Number(a.type_id === typeHere));
    return [
      ...(here || foldersNext(1) ? ([{ id: "undo", label: leaving(T.workspace.undoIt), icon: <Undo2 {...icon} />, run: () => void undo(1) }] as Command[]) : []),
      ...(here || foldersNext(-1) ? ([{ id: "redo", label: leaving(T.workspace.redoIt), icon: <Redo2 {...icon} />, run: () => void undo(-1) }] as Command[]) : []),
      ...(here
        ? ([
            ...(ed.editing
              ? [{ id: "edit", label: T.workspace.doneEditing, icon: <Check {...icon} />, run: ed.done }]
              : entry.archived
                ? [{ label: T.workspace.unarchive, icon: <RotateCcw {...icon} />, run: () => reload(restoreEntry(entry.id)) }]
                : [
                    { id: "edit", label: leaving(T.workspace.editNamed(named(entry.name))), icon: <Pencil {...icon} />, run: () => ed.setEditing(true) },
                    { label: leaving(T.workspace.archiveNamed(named(entry.name))), icon: <Archive {...icon} />, run: () => reload(archiveEntry(entry.id)) },
                  ]),
            ...(entry.archived ? [] : [{ label: T.files.add, icon: <Paperclip {...icon} />, run: () => inArticle(() => fileActions.current?.choose?.()) }]),
            { id: "view", label: entryView === "facts" ? T.views.showArticle : T.views.showFacts, icon: entryView === "facts" ? <BookOpen {...icon} /> : <ListTree {...icon} />, run: turnView },
            ...(contents.current ? [{ id: "contents", label: T.contents.go, icon: <TableOfContents {...icon} />, run: contents.current.go }] : []),
            { id: "history", label: leaving(T.workspace.historyNamed(named(entry.name))), icon: <FileClock {...icon} />, run: openHistory },
            { label: T.ties.of(named(entry.name)), icon: <Network {...icon} />, run: () => openTies(entry) },
          ] as Command[])
        : []),
      ...(isTies(active) ? (tiesActions.current?.chart() ?? []).map(({ label, icon, run }): Command => ({ label, icon, run })) : []),
      ...saved.list.filter((v) => !v.broken).map((v): Command => ({ label: T.savedViews.use(named(v.name)), icon: <Network {...icon} />, run: () => saved.use(v) })),
      ...(active === OVERVIEW ? [{ label: T.rename.universe, icon: <Pencil {...icon} />, run: () => setRenaming(true) }] : []),
      ...(pictureActions.current?.() ?? []).map(({ label, icon, run }): Command => ({ label, icon, run })),
      { id: "asOf", label: T.asOf.see, icon: <Clock {...icon} />, run: () => setAskingDate(true) },
      ...(past ? [{ label: T.asOf.back, icon: <Clock {...icon} />, run: backToNow }] : []),
      { id: "search", label: T.workspace.search, icon: <Search {...icon} />, run: () => setSearching(true) },
      ...types.map((t): Command => ({ id: t.type_id === typeHere ? "newEntry" : undefined, label: leaving(T.workspace.newEntryIn(t.name)), icon: <Plus {...icon} />, run: () => void newEntry(t.type_id) })),
      { label: T.workspace.newType, icon: <Plus {...icon} />, run: askNewType },
      { label: T.kinds.newKind, icon: <Plus {...icon} />, run: () => openKind("", "") },
      ...kinds.map((k): Command => ({ label: leaving(T.relationships.editKind(k.name)), icon: <Waypoints {...icon} />, run: () => openKind(k.id, k.name) })),
      ...types.map((t): Command => ({ label: T.workspace.openNamed(t.name), icon: <BookOpen {...icon} />, run: () => openCategory(t) })),
      ...types.map((t): Command => ({ label: leaving(T.workspace.editTypeNamed(t.name)), icon: <Pencil {...icon} />, run: () => editType(t.type_id, t.name) })),
      ...(active !== OVERVIEW
        ? ([
            { id: "overview", label: T.workspace.overview, icon: <BookOpen {...icon} />, run: () => open({ id: OVERVIEW, name: T.workspace.overview }) },
            { id: "closePage", label: T.workspace.closePage, icon: <X {...icon} />, run: () => closeTab(active) },
            { id: "details", label: showDetails ? T.workspace.hideDetails : T.workspace.showDetails, icon: showDetails ? <PanelRightClose {...icon} /> : <PanelRightOpen {...icon} />, run: toggleDetails },
          ] as Command[])
        : []),
      ...(pos > 0 ? ([{ id: "back", label: T.workspace.back, icon: <ArrowLeft {...icon} />, run: () => go(-1) }] as Command[]) : []),
      ...(pos < history.length - 1 ? ([{ id: "forward", label: T.workspace.forward, icon: <ArrowRight {...icon} />, run: () => go(1) }] as Command[]) : []),
      { id: "theme", label: theme === "dark" ? T.common.lightMode : T.common.darkMode, icon: <SunMoon {...icon} />, run: toggleTheme },
      { label: T.workspace.shortcuts, icon: <Keyboard {...icon} />, run: () => setDialog("shortcuts") },
      { label: T.workspace.closeUniverse, icon: <LogOut {...icon} />, run: () => leave("universe") },
    ];
  };
  press.current = (id) => (id === "palette" ? setDialog("palette") : commands().find((c) => c.id === id)?.run());

  /** A tab's menu: the ways of closing, then what its entry, type or kind can do. */
  const tabMenu = (at: Target): MenuItem[][] => {
    const id = at.tab!;
    const i = tabs.findIndex((t) => t.id === id);
    const close = (label: string, gone: Tab[], keys = ""): MenuItem => ({ label, keys, disabled: !gone.length, icon: <X size={15} aria-hidden="true" />, run: () => closeTabs(gone.map((t) => t.id)) });
    const thing = at.owner.replace(/^(type|kind):/, "");
    const name = categories?.find((c) => TYPE + c.type_id === at.owner)?.name ?? kinds.find((k) => KIND + k.id === at.owner)?.name ?? at.name;
    return [
      [
        close(T.tabs.close, i < 0 ? [] : [tabs[i]], id === active ? shortcuts.closePage : ""),
        close(T.tabs.others, i < 0 ? [] : tabs.filter((t) => t.id !== id)),
        close(T.tabs.right, i < 0 ? [] : tabs.slice(i + 1)),
        close(T.tabs.all, tabs),
      ],
      // The Overview, and a kind not yet saved, have nothing of their own.
      i < 0 || !thing ? [] : menu({ ...at, tab: undefined, ties: isTies(id), archived: wasArchived.current.get(id.replace(TIES, "")), name }, true)[0],
    ];
  };

  /** Goes to a box of the entry's page, by its id. */
  const editBox = (box: string) =>
    writing(() => {
      flushSync(() => latest.current.setEditing(true));
      document.getElementById(box)?.focus();
    });
  /** Leads to the sources or the author's notes; both stand in the article only. */
  const toWritten = (part: Written): MenuItem => {
    const [text, edit, add] = part === "notes" ? [ed.draft?.author_notes, T.notes.edit, T.notes.add] : [ed.draft?.sources, T.sources.edit, T.sources.add];
    return {
      label: leaving(text?.trim() ? edit : add),
      icon: part === "notes" ? <Lock size={15} aria-hidden="true" /> : <Quote size={15} aria-hidden="true" />,
      run: () => inArticle(() => editBox(boxOf(part))),
    };
  };
  /** A date of the chronology, which can stand in more than one box: the first is its own. */
  const ofDate = (boxes: string[]): MenuItem[] =>
    boxes.map((box, i) => {
      const label = i ? T.chronology.editNamed(ed.fields.find((f) => box === `field-${f.key}-from`)?.label ?? box) : T.chronology.edit;
      return { label: leaving(label), icon: <Pencil size={15} aria-hidden="true" />, run: () => editBox(box) };
    });
  /** Leads from a date to the world as it was then. `boxes` as for `ofDate`: those that say the same are one date. */
  const ofThen = (boxes: string[]): MenuItem[] => {
    const all = boxes.flatMap((box) => {
      const [, key, end] = /^(?:date|field-(.+))-(from|to)$/.exec(box) ?? [];
      const dates = (key ? parse(ed.draft!.attributes)[key] : parse(ed.draft!.dates_meta)) as Record<string, { entered?: string }> | undefined;
      const words = end && dates?.[end]?.entered;
      return words ? [{ words, see: () => lookFrom({ id: ed.draft!.id, relationship: false, field: key ?? null, end }) }] : [];
    });
    return seen(all.filter((d, i) => all.findIndex((x) => x.words === d.words) === i));
  };
  const seen = (dates: { words: string; see: () => void }[]): MenuItem[] =>
    dates.map(({ words, see }) => ({ label: dates.length > 1 ? T.asOf.seeAt(words) : T.asOf.seeThen, icon: <Clock size={15} aria-hidden="true" />, run: see }));
  const ofWritten = (part: Written, name: string): MenuItem[] => {
    const one = part === "sources" && name !== T.sources.heading;
    const text = one ? name : part === "notes" ? ed.draft?.author_notes : ed.draft?.sources;
    return [
      ...(entry!.archived ? [] : [toWritten(part)]),
      { label: one ? T.sources.copy : part === "notes" ? T.notes.copy : T.sources.copyAll, icon: <Copy size={15} aria-hidden="true" />, disabled: !text?.trim(), run: () => void navigator.clipboard.writeText(text!).then(() => say(T.calc.copied)).catch(fail) },
    ];
  };
  /** What can be done with a result on the entry's page. */
  const ofResult = (key: string): MenuItem[] => {
    const how = document.querySelector<HTMLElement>(`[data-how="${key}"]`);
    const shown = ed.draft?.calculated.find((c) => c.key === key)?.shown;
    return [
      { label: T.calc.how, icon: <Calculator size={15} aria-hidden="true" />, disabled: !how, run: () => how!.click() },
      { label: T.calc.copyResult, icon: <Copy size={15} aria-hidden="true" />, disabled: !shown, run: () => void navigator.clipboard.writeText(shown!).then(() => say(T.calc.copied)).catch(fail) },
      { label: T.calc.changeAny, icon: <Pencil size={15} aria-hidden="true" />, run: () => void explainCalculation(timeline, entry!.id, key).then((why) => editType(why.type_id, why.type_name, why.field_id)).catch(fail) },
    ];
  };

  /** The right-click menu: what can be done with a card or sidebar line, or with the page itself. */
  const menu = (at: Target, isCard: boolean): MenuItem[][] => {
    if (at.tab !== undefined) return tabMenu(at);
    const id = at.owner.replace(/^(type|entry|kind):/, "");
    const shared = (change: Promise<unknown>) =>
      void change.then(() => (id === active ? reloadEntry() : (setEntries({}), setRevision((r) => r + 1)))).catch(fail);
    const own: MenuItem[] = [];
    if (at.owner.startsWith(FIELD)) return fieldActions.current?.(at.owner.slice(FIELD.length)) ?? [];
    if (at.owner.startsWith(RESULT) && entry) return [ofResult(at.owner.slice(RESULT.length)), ...menu({ owner: `entry:${entry.id}`, name: entry.name }, false)];
    if (at.owner.startsWith(MOMENT) && entry) return [[...ofThen(at.owner.slice(MOMENT.length).split(" ")), ...(entry.archived ? [] : ofDate(at.owner.slice(MOMENT.length).split(" ")))], ...menu({ owner: `entry:${entry.id}`, name: entry.name }, false)];
    if (at.owner.startsWith(WRITTEN) && entry) {
      const part = at.owner.slice(WRITTEN.length) as Written;
      const { label } = toWritten(part);
      return [ofWritten(part, at.name), ...menu({ owner: `entry:${entry.id}`, name: entry.name }, false).map((group) => group.filter((i) => i.label !== label))];
    }
    if (at.owner.startsWith(SIDE) && entry) return [entry.archived || past ? [] : (sidesMenu.current?.side(Number(at.owner.slice(SIDE.length))) ?? []), ...menu({ owner: `entry:${entry.id}`, name: entry.name }, false)];
    if (at.owner.startsWith(FILE)) return fileActions.current?.menu(at.owner.slice(FILE.length)) ?? [];
    if (at.owner === PLACED) return placing.current?.menu() ?? [];
    if (at.owner.startsWith(LINE)) return [...(contents.current?.menu(at.owner.slice(LINE.length)) ?? []), ...menu({ owner, name: at.name }, false)];
    if (at.owner.startsWith(SAVED_VIEW)) return saved.menu(at.owner.slice(SAVED_VIEW.length));
    const many = at.filed === undefined ? null : folderActions.current?.many(id);
    if (many) return many;
    if (at.owner.startsWith("folder:")) return folderActions.current?.folder(at.owner.slice("folder:".length)) ?? [];
    const filing = at.filed === undefined ? [] : (folderActions.current?.entry(id, at.name, at.filed) ?? []);
    if (at.owner === "universe" && !isCard && active === OVERVIEW) own.push({ label: T.rename.item, keys: "F2", icon: <Pencil size={15} aria-hidden="true" />, run: () => setRenaming(true) });
    if (at.owner === "universe" && isCard)
      own.push(
        { label: T.common.open, icon: <BookOpen size={15} aria-hidden="true" />, run: () => open(overview) },
        { label: T.rename.item, icon: <Pencil size={15} aria-hidden="true" />, run: () => ((renameNext.current = true), open(overview)) },
      );
    if (at.owner.startsWith(TYPE)) {
      const type = { type_id: id, name: at.name } as Category;
      if (isCard && active !== at.owner) own.push({ label: T.common.open, icon: <BookOpen size={15} aria-hidden="true" />, run: () => openCategory(type) });
      own.push({ label: leaving(T.workspace.newEntry), keys: id === typeHere ? shortcuts.newEntry : "", icon: <Plus size={15} aria-hidden="true" />, run: () => void newEntry(id) });
      if (active !== EDIT + id) own.push({ label: leaving(T.workspace.editType), icon: <Pencil size={15} aria-hidden="true" />, run: () => editType(id, at.name) });
    } else if (at.owner.startsWith(KIND) && isCard) {
      if (active !== at.owner) own.push({ label: T.common.open, icon: <BookOpen size={15} aria-hidden="true" />, run: () => openKind(id, at.name) });
      const like = kinds.find((k) => k.id === id && !k.damaged);
      if (like) own.push({ label: T.kinds.similar, icon: <Copy size={15} aria-hidden="true" />, run: () => makeSimilar(like) });
      own.push({ label: T.kinds.newKind, icon: <Plus size={15} aria-hidden="true" />, run: () => openKind("", "") });
      own.push({ label: T.kinds.delete, icon: <Trash2 size={15} aria-hidden="true" />, run: () => void deleteRelationshipType(id).then(() => kindDeleted(id)).catch(fail) });
    } else if (at.owner.startsWith("entry:") && (isCard || entry?.id === id)) {
      const archived = isCard && id !== entry?.id ? at.archived : entry?.archived;
      const here = id === active && !!entry;
      // On a relationship's line and on a chart the menu says whom it is about.
      const who = (at.kind || at.ties) && named(at.name);
      if (at.ties && isTies(active) && active !== TIES + id) own.push({ label: T.ties.makeCentreNamed(named(at.name)), keys: T.common.enterKey, icon: <Crosshair size={15} aria-hidden="true" />, run: () => openTies({ id, name: at.name }) });
      if (!here) own.push({ label: who ? T.workspace.openNamed(who) : T.common.open, icon: <BookOpen size={15} aria-hidden="true" />, run: () => open({ id, name: at.name }) });
      if (here && ed.editing) own.push({ label: T.workspace.doneEditing, keys: shortcuts.edit, icon: <Check size={15} aria-hidden="true" />, run: () => void ed.done() });
      else if (!archived)
        own.push({
          label: leaving(who ? T.workspace.editNamed(who) : T.workspace.edit),
          keys: here ? shortcuts.edit : "",
          icon: <Pencil size={15} aria-hidden="true" />,
          run: () => {
            if (here) return ed.setEditing(true);
            editOnLoad.current = id;
            open({ id, name: at.name });
          },
        });
      if (here && isCard && ownPicture) own.push({ label: T.files.viewOwn, icon: <ZoomIn size={15} aria-hidden="true" />, run: () => fileActions.current?.view?.(ownPicture, "") });
      if (here && !archived && !isCard) own.push({ label: T.files.add, icon: <Paperclip size={15} aria-hidden="true" />, run: () => inArticle(() => fileActions.current?.choose?.()) });
      if (here && !archived && !isCard) own.push(toWritten("sources"), toWritten("notes"));
      if (here && !isCard) own.push({ label: entryView === "facts" ? T.views.showArticle : T.views.showFacts, keys: shortcuts.view, icon: entryView === "facts" ? <BookOpen size={15} aria-hidden="true" /> : <ListTree size={15} aria-hidden="true" />, run: turnView });
      if (here && !isCard && contents.current) own.push({ label: T.contents.go, keys: shortcuts.contents, icon: <TableOfContents size={15} aria-hidden="true" />, run: contents.current.go });
      if (here) own.push({ label: leaving(T.common.history), keys: shortcuts.history, icon: <FileClock size={15} aria-hidden="true" />, run: openHistory });
      if (!at.ties) own.push({ label: who ? T.ties.of(who) : T.ties.show, icon: <Network size={15} aria-hidden="true" />, run: () => openTies({ id, name: at.name }) });
      else {
        if (!here) own.push({ label: T.workspace.historyNamed(named(at.name)), icon: <FileClock size={15} aria-hidden="true" />, run: () => openAnd({ id, name: at.name }, () => historyOf(id)) });
        if (!archived) own.push({ label: leaving(T.relationships.addAny), icon: <Plus size={15} aria-hidden="true" />, run: () => openAnd({ id, name: at.name }, () => lineActions.current?.add()) });
      }
      if (archived) own.push({ label: T.common.restore, icon: <RotateCcw size={15} aria-hidden="true" />, run: () => shared(restoreEntry(id).then(() => wasArchived.current.set(id, false))) });
      else if (!(here && ed.editing)) own.push({ label: leaving(who ? T.relationships.archiveNamed(who) : T.workspace.archiveCan), icon: <Archive size={15} aria-hidden="true" />, run: () => shared(archiveEntry(id).then(() => wasArchived.current.set(id, true))) });
    }
    const kind = at.kind;
    const line = at.line;
    const ofSide = line && !entry?.archived && !past ? (sidesMenu.current?.line(line.id) ?? []) : [];
    const ofLine: MenuItem[] = line
      ? seen((["from", "to"] as const).flatMap((end) => (line[end] ? [{ words: line[end], see: () => lookFrom({ id: line.id, relationship: true, field: null, end }) }] : [])))
      : [];
    if (line && !entry?.archived) {
      const does = (run: (a: RelationshipActions) => void) => () => writing(() => lineActions.current && run(lineActions.current));
      if (!line.fixed)
        ofLine.push(
          { label: leaving(T.relationships.editThis), icon: <Pencil size={15} aria-hidden="true" />, run: does((a) => a.edit(line.id)) },
          { label: leaving(T.relationships.addAnother(line.phrase)), icon: <Plus size={15} aria-hidden="true" />, run: does((a) => a.addLike(line.id)) },
        );
      ofLine.push(
        { label: leaving(T.relationships.addAny), icon: <Plus size={15} aria-hidden="true" />, run: does((a) => a.add()) },
        { label: leaving(T.relationships.removeThis), icon: <Trash2 size={15} aria-hidden="true" />, run: does((a) => a.remove(line.id)) },
      );
      if (line.own) ofLine.push({ label: leaving(T.relationships.backToParent), icon: <RotateCcw size={15} aria-hidden="true" />, run: does((a) => a.inherit(line.id)) });
    }
    const ofKind = kind ? [{ label: leaving(T.relationships.editKind(kind.name)), icon: <Waypoints size={15} aria-hidden="true" />, run: () => openKind(kind.id, kind.name) }] : [];
    const moves: MenuItem[] = [
      ...(pos > 0 ? [{ label: T.workspace.back, keys: shortcuts.back, icon: <ArrowLeft size={15} aria-hidden="true" />, run: () => go(-1) }] : []),
      ...(pos < history.length - 1 ? [{ label: T.workspace.forward, keys: shortcuts.forward, icon: <ArrowRight size={15} aria-hidden="true" />, run: () => go(1) }] : []),
    ];
    const allCommands: MenuItem = { label: T.workspace.allCommands, keys: shortcuts.palette, icon: <SquareChevronRight size={15} aria-hidden="true" />, run: () => setDialog("palette") };
    const chart = tiesActions.current;
    if (isCard && chart && at.owner.startsWith(TIE)) {
      const [ofTie = [], ofItsKind = []] = chart.tie(at.owner.slice(TIE.length));
      return [ofTie, [...ofItsKind, ...ofKind], chart.chart(), [...moves, allCommands]];
    }
    if (isCard && chart && at.ties) return [own, kind ? [...chart.kind(kind.id, kind.name), ...ofKind] : [], chart.chart(), [...moves, allCommands]];
    if (isCard) return [own, filing, ofSide, ofLine, ofKind];
    if (chart && tiesOf)
      own.push(
        { label: T.workspace.openNamed(named(tiesOf.name)), icon: <BookOpen size={15} aria-hidden="true" />, run: () => open(tiesOf) },
        { label: leaving(T.relationships.addAny), icon: <Plus size={15} aria-hidden="true" />, run: () => openAnd(tiesOf, () => lineActions.current?.add()) },
      );
    return [
      own,
      chart && tiesOf ? chart.chart() : [],
      [
        ...moves,
        ...((entry && entry.id === active) || foldersNext(1) ? [{ label: leaving(T.workspace.undoIt), keys: shortcuts.undo, icon: <Undo2 size={15} aria-hidden="true" />, run: () => void undo(1) }] : []),
        ...((entry && entry.id === active) || foldersNext(-1) ? [{ label: leaving(T.workspace.redoIt), keys: shortcuts.redo, icon: <Redo2 size={15} aria-hidden="true" />, run: () => void undo(-1) }] : []),
        allCommands,
        { label: T.workspace.search, keys: shortcuts.search, icon: <Search size={15} aria-hidden="true" />, run: () => setSearching(true) },
        { label: T.workspace.newType, icon: <Plus size={15} aria-hidden="true" />, run: askNewType },
        ...(at.within === "folders" ? [{ label: T.folders.newFolder, icon: <FolderPlus size={15} aria-hidden="true" />, run: () => folderActions.current?.newFolder() }] : []),
      ],
      [
        { label: theme === "dark" ? T.common.lightMode : T.common.darkMode, keys: shortcuts.theme, icon: <SunMoon size={15} aria-hidden="true" />, run: toggleTheme },
        { label: T.workspace.closeUniverse, icon: <LogOut size={15} aria-hidden="true" />, run: () => leave("universe") },
      ],
    ];
  };
  const activeCategory = active.startsWith(TYPE) ? categories?.find((c) => TYPE + c.type_id === active) : undefined;

  /** Whether the fact box stands beside or over the text. In the facts view it is the page itself. */
  const boxed = paneled && showDetails && !!entry && entryView === "article";
  const ownPicture = usePicture(`entry:${active}`);
  const tied = (made?: boolean) => {
    stale();
    if (made) setEntries({});
    setRevision((r) => r + 1);
  };
  const ties: Tied = { kinds, types: categories ?? [], revision, canon: (timelines.find((t) => t.id === timeline)?.parent_id ?? null) === null, lines: lineActions, sides: sidesMenu, onChanged: tied, onKind: openKind, onSay: say };
  const details = paneled && showDetails && (
    <aside className={`details${narrow ? " below" : ""}`} aria-label={T.common.details}>
      <div className="sheet">
        {activeCategory ? (
          <>
            <h2 className="side-heading">{T.workspace.type}</h2>
            <p className="side-empty">{T.workspace.countHere(activeCategory.count)}</p>
          </>
        ) : (
          entry && <EntryDetails ed={ed} kept={files.list(entry.id)} onOpen={open} onShared={() => (stale(), setEntries({}))} box={boxed && !narrow && <div className="holder" ref={holdBox} />} onJump={(id) => inArticle(() => jumpTo(id))} />
        )}
      </div>
    </aside>
  );

  return (
    <div className={`workspace${paneled && showDetails && !narrow ? "" : " no-details"}${slim ? " slim" : ""}${drawer ? " drawer" : ""}${past ? " past" : ""}`}>
      <button type="button" className="skip" onClick={toPage}>{T.workspace.skip}</button>
      <div ref={backdrop} className={`backdrop${ed.editing || isEditor(active) ? " low" : isTies(active) ? " whole" : ""}`}>
        <Terrain header={!isTies(active)} {...shownTop.current} />
      </div>
      {searching && <SearchDialog timeline={timeline} types={categories ?? []} save={ed.flush} onOpen={(e) => (open(e), setFound((n) => n + 1))} onClose={() => setSearching(false)} />}
      {askingDate && <AskDate timeline={timeline} onLook={(at) => viewDate(at).then(lookAt)} onClose={() => setAskingDate(false)} />}
      {saved.dialog}
      {dialog === "palette" && <Palette commands={commands()} onClose={() => setDialog(null)} />}
      {dialog === "shortcuts" && <ShortcutsDialog onClose={() => setDialog(null)} />}
      <p aria-live="polite" className={notice && (notice.filed ?? began) === began ? "toast" : "sr-only"}>
        {notice && (notice.filed ?? began) === began && <span key={notice.at}>{notice.text}</span>}
        {notice?.undo && (notice.filed ?? began) === began && (
          <button type="button" className="ghost" onClick={() => (document.querySelector("[aria-modal]") || toPage(), notice.run ? (setNotice(null), notice.run()) : notice.filed === undefined ? void undo(1) : undoFolders())}>
            <Undo2 size={14} aria-hidden="true" /> {T.workspace.undoIt}
          </button>
        )}
      </p>
      <p aria-live="polite" className="sr-only">{opened}</p>
      {drawer && <div className="scrim-drawer" aria-hidden="true" onClick={shutDrawer} />}
      <header className="topbar">
        {slim && (
          <button ref={menuButton} type="button" className="ghost icon" aria-label={T.workspace.sidebar} title={T.workspace.sidebar} aria-expanded={drawer} onClick={() => (drawer ? shutDrawer() : setDrawer(true))}>
            <Menu size={16} aria-hidden="true" />
          </button>
        )}
        <span className="brand">{universe.name}</span>
        <span className="nav">
          <button type="button" className="ghost icon" aria-label={T.workspace.back} title={T.workspace.withKeys(T.workspace.back, shortcuts.back)} aria-disabled={pos === 0} onClick={() => go(-1)}>
            <ArrowLeft size={16} aria-hidden="true" />
          </button>
          <button
            type="button"
            className="ghost icon"
            aria-label={T.workspace.forward}
            title={T.workspace.withKeys(T.workspace.forward, shortcuts.forward)}
            aria-disabled={pos === history.length - 1}
            onClick={() => go(1)}
          >
            <ArrowRight size={16} aria-hidden="true" />
          </button>
        </span>
        <button type="button" className="search" title={T.workspace.search} onClick={() => setSearching(true)}>
          <Search size={15} aria-hidden="true" /> <span className="label">{T.workspace.searchEverything}</span> {shortcuts.search && <kbd aria-hidden="true">{shortcuts.search}</kbd>}
        </button>
        <span className="spacer" />
        <button type="button" className={`ghost clock${past ? " on" : ""}`} title={T.workspace.withKeys(T.asOf.see, shortcuts.asOf)} aria-label={past ? T.asOf.onPage(T.asOf.year(past.short), T.asOf.see) : T.asOf.see} onClick={() => setAskingDate(true)}>
          <Clock size={15} aria-hidden="true" /> {past && <span className="label">{T.asOf.year(past.short)}</span>}
        </button>
        <label className="timeline">
          <History size={15} aria-hidden="true" />
          <span className="sr-only">{T.workspace.timeline}</span>
          <select aria-label={T.workspace.timeline} value={timeline} onChange={(e) => setTimeline(e.target.value)}>
            {(timelines.length ? timelines : [{ id: "canon", name: T.workspace.canon, parent_id: null }]).map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
        </label>
        {paneled && (
          <button
            type="button"
            className="ghost icon"
            aria-label={showDetails ? T.workspace.hidePanel : T.workspace.showPanel}
            title={showDetails ? T.workspace.hidePanel : T.workspace.showPanel}
            onClick={toggleDetails}
          >
            {showDetails ? <PanelRightClose size={16} aria-hidden="true" /> : <PanelRightOpen size={16} aria-hidden="true" />}
          </button>
        )}
        <PageMenu items={menu} typesOf={typesOf} top={{ ...shownTop.current, stale: !here }} actions={pictureActions} page={{ owner, bare: active.startsWith(KIND) || isTies(active), name: categories?.find((c) => TYPE + c.type_id === owner)?.name ?? activeTabName ?? universe.name }} onError={setError} />
        <ThemeButton />
        <button type="button" className="ghost" title={T.workspace.closeUniverse} onClick={() => leave("universe")}>
          <LogOut size={15} aria-hidden="true" /> <span className="label">{T.workspace.closeUniverse}</span>
        </button>
      </header>
      <Band onStep={(at) => void viewDate(at).then(lookAt).catch(fail)} onAsk={() => setAskingDate(true)} onBack={backToNow} />

      <nav
        ref={sidebarRef}
        className="sidebar"
        data-menu={view === "folders" ? "folders" : undefined}
        aria-label={T.workspace.encyclopedia}
        onKeyDown={(e) => {
          if (!drawer) return;
          if (e.key === "Escape") shutDrawer();
          keepFocus(e);
        }}
      >
        <div className="views">
          <span className="switch" role="group" aria-label={T.folders.view}>
            {(["folders", "types"] as const).map((v) => (
              <button key={v} type="button" aria-pressed={view === v} onClick={() => setView(v)}>
                {v === "folders" ? T.folders.folders : T.folders.types}
              </button>
            ))}
          </span>
          {view === "folders" && (
            <button type="button" className="ghost icon" aria-label={T.folders.newFolder} title={T.folders.newFolder} onClick={() => folderActions.current?.newFolder()}>
              <FolderPlus size={15} aria-hidden="true" />
            </button>
          )}
        </div>
        {view === "types" && (<>
        <div className="side-heading with-action">
          <h2>{T.workspace.encyclopedia}</h2>
          <button ref={newTypeButton} type="button" className="ghost icon" aria-label={T.workspace.newType} title={T.workspace.newType} onClick={() => setNewType(newType ? null : { name: "", parent: "" })}>
            <Plus size={14} aria-hidden="true" />
          </button>
        </div>
        </>)}
        {(view === "folders" || !!categories?.length) && (
          <input className="side-filter" aria-label={T.workspace.filter} placeholder={T.workspace.filterHow} value={filter} onChange={(e) => setFilter(e.target.value)} />
        )}
        {view === "types" && newType && (
          <form
            className="new-type"
            onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), cancelNewType())}
            onSubmit={(e) => {
              e.preventDefault();
              submitNewType();
            }}
          >
            <input aria-label={T.workspace.newTypeName} placeholder={T.workspace.newTypeExample} autoFocus value={newType.name} onChange={(e) => setNewType({ ...newType, name: e.target.value })} />
            <select aria-label={T.workspace.newTypeParent} value={newType.parent} onChange={(e) => setNewType({ ...newType, parent: e.target.value })}>
              <option value="">{T.workspace.inheritsNothing}</option>
              {categories?.map((c) => (
                <option key={c.type_id} value={c.type_id}>
                  {T.workspace.inheritsFrom(c.name)}
                </option>
              ))}
            </select>
            <div className="row">
              <button type="button" className="ghost" onClick={cancelNewType}>
                {T.common.cancel}
              </button>
              <button type="submit" className="primary" aria-disabled={!newType.name.trim()}>
                {T.workspace.createType}
              </button>
            </div>
          </form>
        )}
        <FolderTree
          actions={folderActions}
          visible={view === "folders"}
          universe={universe.id}
          timeline={timeline}
          revision={revision}
          filter={filter}
          active={active}
          types={(categories ?? []).map((c) => ({ id: c.type_id, name: c.name }))}
          onFiled={onFiled}
          onUnchanged={onUnchanged}
          onArchive={(ids) => void archiveAll(ids)}
          onError={setError}
          onNotice={say}
          away={slim && !drawer}
          onOpen={open}
          onNewEntry={(type, folder) => void newEntry(type, folder)}
          onShowByType={(id) => void showByType(id)}
          onClearFilter={() => setFilter("")}
        />
        {view === "types" && categories?.length === 0 && <p className="side-empty">{T.workspace.noTypes}</p>}
        <ul className="tree">
          {view === "types" && categories?.map((c) => {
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
                          aria-current={active === e.id ? "page" : undefined}
                          className={`tree-item leaf${active === e.id ? " selected" : ""}`}
                          onClick={() => open(e)}
                        >
                          {named(e.name)}{e.perhaps && <Perhaps />}
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </li>
            );
          })}
        </ul>
        <div className="side-heading with-action">
          <h2>{T.kinds.heading}</h2>
          <button ref={newKindButton} type="button" className="ghost icon" aria-label={T.kinds.newKind} title={T.kinds.newKind} onClick={() => openKind("", "")}>
            <Plus size={14} aria-hidden="true" />
          </button>
        </div>
        {kinds.length === 0 && <p className="side-empty">{T.kinds.none}</p>}
        <ul className="tree">
          {kinds.map((k) => (
            <li key={k.id}>
              <button type="button" data-picture={KIND + k.id} data-name={k.name} data-bare title={k.directed ? T.kinds.bothWays(k.forward_label, k.inverse_label) : k.forward_label} aria-current={active === KIND + k.id ? "page" : undefined} className={`tree-item${active === KIND + k.id ? " selected" : ""}`} onClick={() => openKind(k.id, k.name)}>
                <span className="grow">{named(k.name)}</span> {k.damaged && <TriangleAlert size={13} role="img" aria-label={T.kinds.damaged} />} <span className="count">{k.used}</span>
              </button>
            </li>
          ))}
        </ul>
        {saved.list.length > 0 && (
          <>
            <h2 className="side-heading">{T.savedViews.heading}</h2>
            <ul className="tree">
              {saved.list.map((v) => {
                const inUse = isTies(active) && v.id === saved.using;
                return (
                  <li key={v.id}>
                    <button type="button" data-picture={SAVED_VIEW + v.id} data-name={v.name} data-bare aria-current={inUse || undefined} className={`tree-item${inUse ? " selected" : ""}`} onClick={() => saved.use(v)}>
                      <span className="grow">{named(v.name)}</span> {v.broken && <TriangleAlert size={13} role="img" aria-label={T.savedViews.broken} />}
                    </button>
                  </li>
                );
              })}
            </ul>
          </>
        )}
        <h2 className="side-heading">{T.workspace.tools}</h2>
        <ul className="tree tools">
          <li>
            <button type="button" className={`tree-item${isTies(active) ? " selected" : ""}`} aria-current={isTies(active) ? "page" : undefined} onClick={showTies}>
              <Network size={14} aria-hidden="true" /> {T.ties.chart}
            </button>
          </li>
          <li title={T.workspace.toolsLater}><History size={14} aria-hidden="true" /> {T.workspace.timeline} <small>{T.workspace.later}</small></li>
          <li title={T.workspace.toolsLater}><MapIcon size={14} aria-hidden="true" /> {T.workspace.maps} <small>{T.workspace.later}</small></li>
        </ul>
      </nav>

      <main className="centre">
        <Tabs tabs={[overview, ...tabs]} active={active} archived={(id) => !!wasArchived.current.get(id)} onOpen={open} onClose={closeTab} />
        {error && <p role="alert" className="banner">{error}</p>}
        <div
          ref={page}
          className={`page${isTies(active) ? " whole" : ""}${holding ? " taking" : ""}`}
          role="region"
          aria-label={past ? T.asOf.onPage(named(history[pos].name), past.words) : named(history[pos].name)}
          tabIndex={-1}
          onScroll={(e) => {
            if (e.target === e.currentTarget && backdrop.current) backdrop.current.style.translate = `0 ${-e.currentTarget.scrollTop}px`;
          }}
        >
          {active === OVERVIEW ? (
            <Overview universe={universe} categories={categories} actions={fileActions} onOpen={openCategory} renaming={renaming} onRenaming={setRenaming} />
          ) : active.startsWith(EDIT) ? (
            <TypeEditor
              key={active}
              keep={keepOf(active)}
              typeId={active.slice(EDIT.length)}
              timeline={timeline}
              types={categories ?? []}
              kinds={kinds}
              menu={fieldActions}
              onEditType={editType}
              onChanged={(t, before) => {
                if (before) text.retype((categories ?? []).map((c) => c.type_id).filter((c) => typesAbove(c).some((x) => x.type_id === t.id)), before, t.fields);
                typeChanged(t.id, t.name);
              }}
              onDeleted={() => typeDeleted(active.slice(EDIT.length))}
            />
          ) : active.startsWith(KIND) ? (
            <KindEditor
              key={active === KIND ? `${KIND}${similar}` : active}
              keep={keepOf(active)}
              kindId={active.slice(KIND.length)}
              timeline={timeline}
              types={categories ?? []}
              onSaved={kindSaved}
              onDeleted={() => kindDeleted(active.slice(KIND.length))}
            />
          ) : tiesOf ? (
            <Ties
              actions={tiesActions}
              timeline={timeline}
              timelineName={timelines.find((t) => t.id === timeline)?.name ?? timeline}
              centre={tiesOf}
              kinds={kinds}
              types={categories}
              statuses={ed.statuses}
              view={tiesView}
              onView={setTiesView}
              saved={saved}
              save={ed.flush}
              onOpen={open}
              onCentre={openTies}
              onRead={(id, archived) => wasArchived.current.set(id, archived)}
              onEditTie={(tie, on) => openAnd(on, () => lineActions.current?.edit(tie))}
              onError={setError}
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
                toPage();
              }).catch(fail)}
            />
          ) : entry === null ? (
            <p className="empty">{T.workspace.notHere(named(history[pos].name))}</p>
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
              crumbs={<Crumbs universe={universe.name} types={categories} entry={entry} name={ed.draft?.name ?? entry.name} onUniverse={() => open(overview)} onType={openCategory} />}
              views={<ViewSwitch view={entryView} onView={leaveTextFor} />}
              contents={contents}
              facts={entryView === "facts" ? <Facts ed={ed} list={files.list(entry.id)} files={fileActions} onOpen={open} onEditType={editType} ties={ties} /> : undefined}
              box={boxed && narrow && <div className="holder" ref={holdBox} />}
              onTies={() => openTies(entry)}
              pictures={{
                list: files.list(entry.id),
                placing,
                files: fileActions,
                open: !(ed.draft ?? entry).archived,
                onEdit: () => ed.setEditing(true),
                onKeep: (sha) => files.keep(timeline, entry.id, sha),
                onSay: say,
              }}
            >
              {ed.draft && (
                <Attachments
                  key={`files|${timeline}|${ed.draft.id}`}
                  files={files}
                  id={ed.draft.id}
                  timeline={timeline}
                  canon={(timelines.find((t) => t.id === timeline)?.parent_id ?? null) === null}
                  editing={ed.editing}
                  shown={entryView === "article"}
                  onShow={() => flushSync(() => setEntryView("article"))}
                  open={!ed.draft.archived}
                  actions={fileActions}
                  text={ed.draft.body_md}
                  placing={placing}
                  onEdit={() => ed.setEditing(true)}
                  onSay={say}
                  // The answer can come when another page is open: its Undo would take back something else.
                  onRemoved={(words) => shownNow.current === `${timeline}|${entry.id}` && say(words, true)}
                  onError={setError}
                  onEmptied={toPage}
                />
              )}
              {ed.draft && entryView === "facts" && (
                <Chronology
                  key={`chron|${timeline}|${ed.draft.id}`}
                  ed={ed}
                  revision={revision}
                  canon={ties.canon}
                  kinds={kinds}
                  onOpen={open}
                />
              )}
              {ed.draft && (
                <Relationships
                  key={`rels|${timeline}|${ed.draft.id}`}
                  actions={lineActions}
                  timeline={timeline}
                  ed={ed}
                  revision={revision}
                  canon={(timelines.find((t) => t.id === timeline)?.parent_id ?? null) === null}
                  kinds={kinds}
                  types={categories ?? []}
                  onOpen={open}
                  onChanged={tied}
                  // The answer can come when another page is open: its Undo would take back something else.
                  onRemoved={(text) => shownNow.current === `${timeline}|${entry.id}` && say(text, true)}
                  onKind={openKind}
                  onSay={say}
                  onTies={() => openTies(entry)}
                />
              )}
            </EntryArticle>
          ) : null}
          {narrow && <div key="details" className="holder" ref={hold} />}
        </div>
      </main>

      {!narrow && <div className="holder" ref={hold} />}
      {createPortal(details, holder)}
      {boxed && createPortal(<EntryBox ed={ed} list={files.list(entry.id)} files={fileActions} head={!narrow} onOpen={open} onEditType={editType} ties={ties} />, boxHolder)}
      {showHistory && ed.draft && (
        <EntryHistory
          ed={ed}
          kinds={kinds}
          now={{ ...ed.draft, attachments: files.list(ed.draft.id) }}
          timeline={timeline}
          timelineName={timelines.length > 1 ? (timelines.find((t) => t.id === timeline)?.name ?? timeline) : null}
          onClose={() => setShowHistory(false)}
          onRestored={(saved) => {
            setShowHistory(false);
            files.put(saved.entry.id, saved.entry.attachments ?? []);
            files.gone(saved.entry.id, saved.files_gone);
            if (saved.worked_out_now?.length) say(T.history.workedOut(saved.worked_out_now.join(", ")));
            renamePages(saved.entry.id, saved.entry.name);
            text.forgetText();
            ed.setProblems(saved.problems);
            // At once: typing on the old text would save it over the restored one.
            setEntry(saved.entry);
            reloadEntry();
          }}
        />
      )}
      {asking && <UnappliedDialog names={asking.ids.map((id) => named(thingName(id)))} onKeep={keepOn} onDiscard={discard} />}
      {deleting && entry && (
        <DeleteDialog
          entry={entry}
          onClose={() => setDeleting(false)}
          onDeleted={() => {
            setDeleting(false);
            text.forgetEntry(entry.id);
            dropPages((t) => t.id === entry.id || t.id === TIES + entry.id);
          }}
        />
      )}
    </div>
  );
}

function Overview({
  universe,
  categories,
  actions,
  onOpen,
  renaming,
  onRenaming,
}: {
  universe: UniverseInfo;
  categories: Category[] | null;
  actions: RefObject<FileActions | null>;
  onOpen: (c: Category) => void;
  renaming: boolean;
  onRenaming: (on: boolean) => void;
}) {
  const pencil = useRef<HTMLButtonElement>(null);
  /** The focus goes back to the pencil once it is there again. */
  const back = useRef(false);
  useEffect(() => {
    if (renaming || !back.current) return;
    back.current = false;
    pencil.current?.focus();
  }, [renaming]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // In the sidebar F2 is for folders.
      const at = document.activeElement;
      if (e.key !== "F2" || e.defaultPrevented || (at !== document.body && !at?.closest(".page")) || document.querySelector("[aria-modal], [role=menu]")) return;
      e.preventDefault();
      onRenaming(true);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  const total = categories?.reduce((n, c) => n + c.count, 0) ?? 0;
  return (
    <article>
      <div className="title-row">
        <h1 className={renaming ? "sr-only" : "title"}>{universe.name}</h1>
        {renaming ? (
          <UniverseName
            path={universe.path}
            name={universe.name}
            onDone={(left) => {
              back.current = !left;
              onRenaming(false);
            }}
          />
        ) : (
          <button ref={pencil} type="button" className="ghost icon" aria-label={T.rename.universe} title={T.workspace.withKeys(T.rename.universe, "F2")} onClick={() => onRenaming(true)}>
            <Pencil size={15} aria-hidden="true" />
          </button>
        )}
      </div>
      <p className="subtitle">{T.workspace.universeOverview}</p>
      {categories?.length === 0 ? (
        <div className="empty">
          <p className="empty-title">{T.workspace.noKinds}</p>
          <p>
            {T.workspace.noKindsHow}
          </p>
        </div>
      ) : (
        categories && (
          <>
            <p>{asOf.now() ? T.asOf.total(total) : T.workspace.total(total, categories.length)}</p>
            <ul className="stat-grid">
              {categories.map((c) => (
                <li key={c.type_id}>
                  <button
                    type="button"
                    className="card-button"
                    data-picture={TYPE + c.type_id}
                    data-name={c.name}
                    onClick={() => onOpen(c)}
                  >
                    <Terrain owner={TYPE + c.type_id} seed={c.type_id} zoom={110} />
                    <span className="stat">{c.count}</span>{" "}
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
      <EntryFiles />
      <UnusedFiles actions={actions} />
      <Export path={universe.path} />
      <p className="facts">
        {T.workspace.created(universe.created_at.slice(0, 10), universe.schema_version)}{" "}
        <span className="path">{universe.path}</span>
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
        <div className="title-block">
          <h1 className="title">{name}</h1>
          <p className="subtitle">{entries ? T.common.count(entries.length) : T.common.loading}</p>
        </div>
        <span className="title-actions">
          <button type="button" className="primary" onClick={onNew}>
            <Plus size={14} aria-hidden="true" /> {T.workspace.newEntry}
          </button>
          <button type="button" className="ghost" onClick={onEdit}>
            <Pencil size={14} aria-hidden="true" /> {T.workspace.editType}
          </button>
        </span>
      </div>
      {entries?.length === 0 && <p className="muted">{T.workspace.noEntries}</p>}
      <ul className="entry-list">
        {entries?.map((e) => (
          <li key={e.id}>
            <button type="button" className="card-button" data-picture={`entry:${e.id}`} data-name={e.name} onClick={() => onOpen(e)}>
              <Terrain owner={`entry:${e.id}`} seed={e.id} zoom={85} />
              <span className="entry-name">{named(e.name)}</span>
              {e.perhaps && <Perhaps />}
              <span className="muted">{e.summary || T.workspace.noSummary}</span>
            </button>
          </li>
        ))}
      </ul>
      {archived.length > 0 && (
        <section className="archived">
          <button type="button" className="tree-item" aria-expanded={showArchived} onClick={() => setShowArchived(!showArchived)}>
            {showArchived ? <ChevronDown size={14} aria-hidden="true" /> : <ChevronRight size={14} aria-hidden="true" />}
            {T.workspace.archivedCount(archived.length)}
          </button>
          {showArchived && (
            <ul className="entry-list">
              {archived.map((e) => (
                <li key={e.id} className="archived-row">
                  <button type="button" className="card-button" data-archived data-picture={`entry:${e.id}`} data-name={e.name} onClick={() => onOpen(e)}>
                    <Terrain owner={`entry:${e.id}`} seed={e.id} zoom={85} />
                    <span className="entry-name">{named(e.name)}</span>
                    <span className="muted">{T.workspace.archivedHow}</span>
                  </button>
                  <button type="button" className="ghost" aria-label={T.workspace.restoreNamed(named(e.name))} onClick={() => onRestore(e.id)}>
                    <RotateCcw size={14} aria-hidden="true" /> {T.common.restore}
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

