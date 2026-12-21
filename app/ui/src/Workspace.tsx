import { ArrowLeft, ArrowRight, ChevronDown, ChevronRight, History, LogOut, Map as MapIcon, Network, PanelRightClose, PanelRightOpen, Pencil, Plus, Search, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  type Category,
  createType,
  type Entry,
  type EntrySummary,
  errorMessage,
  getEntry,
  listCategories,
  listEntries,
  listTimelines,
  type TimelineInfo,
  type UniverseInfo,
} from "./api";
import ThemeButton from "./ThemeButton";
import TypeEditor from "./TypeEditor";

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
    setEntry(undefined);
    setError(null);
    if (active === OVERVIEW || active.startsWith(TYPE) || active.startsWith(EDIT)) return;
    let live = true;
    getEntry(timeline, active)
      .then((e) => live && setEntry(e))
      .catch(fail);
    return () => {
      live = false;
    };
  }, [active, timeline]);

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
  const typeDeleted = (typeId: string) => {
    const gone = (t: Tab) => t.id === TYPE + typeId || t.id === EDIT + typeId;
    setTabs((t) => t.filter((x) => !gone(x)));
    // Drop its pages from history so Back can't return to a type that no longer exists.
    const kept = history.filter((x, i) => i === 0 || !gone(x));
    setHistory([...kept, ...(kept[kept.length - 1].id === OVERVIEW ? [] : [{ id: OVERVIEW, name: "Overview" }])]);
    setPos(kept[kept.length - 1].id === OVERVIEW ? kept.length - 1 : kept.length);
    setEntries({});
    setRevision((r) => r + 1);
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
  const visible = (list: EntrySummary[]) => (needle ? list.filter((e) => e.name.toLowerCase().includes(needle)) : list);
  /** Back and forward reopen a page's tab if it was closed since. */
  const go = (step: number) => {
    const to = pos + step;
    if (to < 0 || to >= history.length) return;
    const page = history[to];
    if (page.id !== OVERVIEW) setTabs((t) => (t.some((x) => x.id === page.id) ? t : [...t, page]));
    setPos(to);
  };
  const goRef = useRef(go);
  goRef.current = go;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.altKey || (e.key !== "ArrowLeft" && e.key !== "ArrowRight")) return;
      e.preventDefault();
      goRef.current(e.key === "ArrowLeft" ? -1 : 1);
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
  const activeTabName = tabs.find((t) => t.id === active)?.name;
  const activeCategory = active.startsWith(TYPE) ? categories?.find((c) => TYPE + c.type_id === active) : undefined;

  return (
    <div className={`workspace${active !== OVERVIEW && !active.startsWith(EDIT) && showDetails ? "" : " no-details"}`}>
      <header className="topbar">
        <span className="brand">{universe.name}</span>
        <span className="nav">
          <button type="button" className="ghost icon" aria-label="Back" title="Back (Alt+Left)" aria-disabled={pos === 0} onClick={() => go(-1)}>
            <ArrowLeft size={16} aria-hidden="true" />
          </button>
          <button
            type="button"
            className="ghost icon"
            aria-label="Forward"
            title="Forward (Alt+Right)"
            aria-disabled={pos === history.length - 1}
            onClick={() => go(1)}
          >
            <ArrowRight size={16} aria-hidden="true" />
          </button>
        </span>
        <label className="search">
          <Search size={15} aria-hidden="true" />
          <input aria-label="Filter entries" placeholder="Filter by name" value={filter} onChange={(e) => setFilter(e.target.value)} />
        </label>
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
        <ThemeButton />
        <button type="button" className="ghost" onClick={onClose}>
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
                <button type="button" className="tree-item" aria-expanded={isOpen} onClick={() => toggle(c.type_id)}>
                  {isOpen ? <ChevronDown size={14} aria-hidden="true" /> : <ChevronRight size={14} aria-hidden="true" />}
                  <span className="grow">{c.name}</span> <span className="count">{c.count}</span>
                </button>
                {isOpen && (
                  <ul className="tree">
                    {shown.map((e) => (
                      <li key={e.id}>
                        <button
                          type="button"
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
        <div className="page">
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
            <CategoryPage name={activeTabName ?? ""} entries={(() => {
                const list = listOf(active.slice(TYPE.length));
                return list && visible(list);
              })()} onOpen={open} onEdit={() => editType(active.slice(TYPE.length), activeTabName ?? "")} />
          ) : entry === null ? (
            <p className="muted">{activeTabName} isn't part of this timeline.</p>
          ) : entry ? (
            <Article entry={entry} />
          ) : null}
        </div>
      </main>

      {active !== OVERVIEW && !active.startsWith(EDIT) && showDetails && (
      <aside className="details" aria-label="Details">
        {activeCategory ? (
          <>
            <div className="side-heading">Type</div>
            <p className="side-empty">
              {activeCategory.count} {activeCategory.count === 1 ? "entry" : "entries"} in this timeline
            </p>
          </>
        ) : (
          entry && <Infobox entry={entry} onOpen={open} />
        )}
      </aside>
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
                    aria-label={`Open ${c.name}, ${c.count} ${c.count === 1 ? "entry" : "entries"}`}
                    onClick={() => onOpen(c)}
                  >
                    <span className="stat">{c.count}</span>
                    <span className="muted">{c.name}</span>
                  </button>
                </li>
              ))}
            </ul>
          </>
        )
      )}
      <p className="facts">
        Created {universe.created_at.slice(0, 10)} · Format version {universe.schema_version} ·{" "}
        <span className="path">{universe.path}</span>
      </p>
    </article>
  );
}

function CategoryPage({
  name,
  entries,
  onOpen,
  onEdit,
}: {
  name: string;
  entries: EntrySummary[] | undefined;
  onOpen: (e: EntrySummary) => void;
  onEdit: () => void;
}) {
  return (
    <article>
      <div className="title-row">
        <h1 className="title">{name}</h1>
        <button type="button" className="ghost" onClick={onEdit}>
          <Pencil size={14} aria-hidden="true" /> Edit type
        </button>
      </div>
      <p className="subtitle">{entries ? `${entries.length} ${entries.length === 1 ? "entry" : "entries"}` : "Loading…"}</p>
      {entries?.length === 0 && <p className="muted">No entries of this type in this timeline yet.</p>}
      <ul className="entry-list">
        {entries?.map((e) => (
          <li key={e.id}>
            <button type="button" className="card-button" onClick={() => onOpen(e)}>
              <span className="entry-name">{e.name}</span>
              <span className="muted">{e.summary || "No summary yet"}</span>
            </button>
          </li>
        ))}
      </ul>
    </article>
  );
}

function Article({ entry }: { entry: Entry }) {
  const paragraphs = entry.body_md.split(/\n\s*\n/).filter((p) => p.trim());
  return (
    <article>
      <h1 className="title">{entry.name}</h1>
      <p className="subtitle">
        {entry.type_name} · <span className="tag">{entry.canon_label}</span>
      </p>
      {entry.summary && <p className="lede">{entry.summary}</p>}
      {paragraphs.map((p, i) => (
        <p key={i}>{p}</p>
      ))}
      {!entry.summary && paragraphs.length === 0 && <p className="muted">Nothing written yet.</p>}
    </article>
  );
}

/** JSON text from the core; a damaged value shows as empty rather than breaking the page. */
function parse(json: string): Record<string, unknown> {
  try {
    const v = JSON.parse(json);
    return v && typeof v === "object" && !Array.isArray(v) ? v : {};
  } catch {
    return {};
  }
}

const show = (v: unknown) => (typeof v === "string" ? v : JSON.stringify(v));

function Infobox({ entry, onOpen }: { entry: Entry; onOpen: (e: EntrySummary) => void }) {
  const dates = parse(entry.dates_meta) as Record<string, { entered?: string } | undefined>;
  const rows: [string, string][] = [
    ...(dates.from?.entered ? [["From", dates.from.entered] as [string, string]] : []),
    ...(dates.to?.entered ? [["To", dates.to.entered] as [string, string]] : []),
    ...Object.entries(parse(entry.attributes)).map(([k, v]) => [k, show(v)] as [string, string]),
  ];
  return (
    <>
      <div className="side-heading">{entry.type_name}</div>
      {rows.length > 0 && (
        <dl className="infobox">
          {rows.map(([k, v]) => (
            <div key={k}>
              <dt>{k}</dt>
              <dd>{v}</dd>
            </div>
          ))}
        </dl>
      )}
      <div className="side-heading">Linked from</div>
      {entry.linked_from.length === 0 ? (
        <p className="side-empty">Nothing links here yet</p>
      ) : (
        <ul className="tree">
          {entry.linked_from.map((l) => (
            <li key={l.id}>
              <button type="button" className="tree-item leaf link" onClick={() => onOpen(l)}>
                {l.name}
              </button>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
