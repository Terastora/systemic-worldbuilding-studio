import { Archive, ArchiveRestore, Copy, DatabaseBackup, Eye, FileJson, FolderOpen, Plus, SunMoon, Trash2 } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  backUp,
  closeUniverse,
  createUniverse,
  duplicateUniverse,
  errorMessage,
  exportedText,
  exportUniverse,
  forgetUniverse,
  listUniverses,
  onCloseRequest,
  onCoreEvent,
  openUniverse,
  restoreBackup,
  setArchived,
  type UniverseInfo,
  type UniverseSummary,
} from "./api";
import { type MenuItem, PageMenu, type Target } from "./pictures";
import Terrain from "./Terrain";
import { useTheme } from "./theme";
import ThemeButton from "./ThemeButton";
import Workspace from "./Workspace";

export default function App() {
  const [current, setCurrent] = useState<UniverseInfo | null>(null);
  const [universes, setUniverses] = useState<UniverseSummary[]>([]);
  const [showArchived, setShowArchived] = useState(false);
  const [parent, setParent] = useState("");
  const [name, setName] = useState("");
  const [template, setTemplate] = useState("");
  const [yearDays, setYearDays] = useState("365");
  const [folder, setFolder] = useState("");
  const [archive, setArchive] = useState("");
  const [restoreTo, setRestoreTo] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [theme, toggleTheme] = useTheme();
  const newFolder = useRef<HTMLInputElement>(null);
  const oldFolder = useRef<HTMLInputElement>(null);

  const refresh = useCallback(() => {
    listUniverses(showArchived)
      .then((list) => setUniverses(list ?? []))
      .catch((err) => setError(errorMessage(err)));
  }, [showArchived]);
  useEffect(refresh, [refresh]);

  // Which universe is open is driven only by core events, so the UI cannot drift from the backend.
  useEffect(() => {
    const unlisten = onCoreEvent((e) => {
      if (e.type === "UniverseOpened") setCurrent(e);
      if (e.type === "UniverseClosed") {
        setCurrent((c) => (c?.id === e.id ? null : c));
        refresh();
      }
    });
    return () => void unlisten.then((stop) => stop());
  }, [refresh]);

  useEffect(() => {
    const unlisten = onCloseRequest();
    return () => void unlisten.then((stop) => stop()).catch(() => {});
  }, []);

  const run = (action: () => Promise<unknown>) => {
    setError(null);
    setNotice(null);
    action()
      .then(refresh)
      .catch((err) => setError(errorMessage(err)));
  };

  const menu = (at: Target, isCard: boolean): MenuItem[][] => {
    const u = isCard && universes.find((x) => `dir:${x.path}` === at.owner);
    const remove = u && { label: "Remove from list (keeps the folder)", icon: <Trash2 size={15} aria-hidden="true" />, run: () => run(() => forgetUniverse(u.path)) };
    if (u && !u.info) return [[remove as MenuItem]];
    if (u)
      return [
        [
          { label: "Open", icon: <FolderOpen size={15} aria-hidden="true" />, run: () => run(() => openUniverse(u.path)) },
          {
            label: "Back up now",
            icon: <DatabaseBackup size={15} aria-hidden="true" />,
            run: () => run(() => backUp(u.path).then((b) => setNotice(`Backed up to ${b.path}`))),
          },
          { label: "Export", icon: <FileJson size={15} aria-hidden="true" />, run: () => run(() => exportUniverse(u.path).then((e) => setNotice(exportedText(e)))) },
          { label: "Duplicate", icon: <Copy size={15} aria-hidden="true" />, run: () => run(() => duplicateUniverse(u.path)) },
          u.info?.archived
            ? { label: "Unarchive", icon: <ArchiveRestore size={15} aria-hidden="true" />, run: () => run(() => setArchived(u.path, false)) }
            : { label: "Archive", icon: <Archive size={15} aria-hidden="true" />, run: () => run(() => setArchived(u.path, true)) },
        ],
        [remove as MenuItem],
      ];
    return [
      [
        { label: "New universe", icon: <Plus size={15} aria-hidden="true" />, run: () => newFolder.current?.focus() },
        { label: "Open a universe folder", icon: <FolderOpen size={15} aria-hidden="true" />, run: () => oldFolder.current?.focus() },
      ],
      [
        { label: showArchived ? "Hide archived universes" : "Show archived universes", icon: <Eye size={15} aria-hidden="true" />, run: () => setShowArchived(!showArchived) },
        { label: theme === "dark" ? "Light mode" : "Dark mode", icon: <SunMoon size={15} aria-hidden="true" />, run: toggleTheme },
      ],
    ];
  };

  const templates = universes.filter((u) => u.info && !u.info.archived);

  const status = <p role="status" className="sr-only">{current ? `Open: ${current.name} (${current.path})` : "No universe open"}</p>;

  if (current)
    return (
      <>
        {status}
        <Workspace key={current.path} universe={current} onClose={() => run(closeUniverse)} />
      </>
    );

  return (
    <div className="start">
      {status}
      <div className="backdrop">
        <Terrain owner="start" seed="Systemic" zoom={330} />
      </div>
      <header className="start-header">
        <h1>Systemic Worldbuilding Studio</h1>
        <span className="spacer" />
        <PageMenu page={{ owner: "start", name: "Start page" }} items={menu} reload={universes} onError={setError} />
        <ThemeButton />
      </header>
      {error && <p role="alert" className="banner">{error}</p>}
      {notice && <p role="status" className="banner notice">{notice}</p>}

      <div className="start-grid">
        <section>
          <div className="panel-head">
            <h2>Your universes</h2>
            <label className="check">
              <input type="checkbox" checked={showArchived} onChange={(e) => setShowArchived(e.target.checked)} /> Show archived
            </label>
          </div>
          {universes.length === 0 && (
            <div className="empty">
              <p className="empty-title">Start your first universe</p>
              <p>Create one here, or open a universe folder you already have.</p>
            </div>
          )}
          <ul className="universe-list">
            {universes.map((u) => (
              // The whole card opens the universe for the mouse; keyboard users have the Open button.
              <li
                key={u.path}
                data-picture={`dir:${u.path}`}
                data-name={u.info?.name ?? u.path}
                data-bare={u.info ? undefined : ""}
                className={`universe-card${u.info ? " openable" : " unavailable"}`}
                onClick={u.info ? () => run(() => openUniverse(u.path)) : undefined}
              >
                <Terrain owner={`dir:${u.path}`} seed={u.info?.id ?? u.path} zoom={160} />
                <div className="universe-main">
                  <span className="universe-name">{u.info?.name ?? u.path}</span>
                  {u.info?.archived && <span className="tag">Archived</span>}
                  <small>{u.problem ?? u.path}</small>
                  <small>Last opened {u.last_opened.slice(0, 16).replace("T", " ")} UTC</small>
                </div>
                <div className="universe-actions" onClick={(e) => e.stopPropagation()}>
                  {u.info && (
                    <>
                      <button type="button" className="primary" aria-label={`Open ${u.info.name}`} onClick={() => run(() => openUniverse(u.path))}>
                        Open
                      </button>
                      <button type="button" className="ghost icon" aria-label={`Duplicate ${u.info.name}`} title="Duplicate" onClick={() => run(() => duplicateUniverse(u.path))}>
                        <Copy size={15} aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        className="ghost icon"
                        aria-label={`${u.info.archived ? "Unarchive" : "Archive"} ${u.info.name}`}
                        title={u.info.archived ? "Unarchive" : "Archive"}
                        onClick={() => run(() => setArchived(u.path, !u.info!.archived))}
                      >
                        {u.info.archived ? <ArchiveRestore size={15} aria-hidden="true" /> : <Archive size={15} aria-hidden="true" />}
                      </button>
                    </>
                  )}
                  <button type="button" className="ghost icon" aria-label={`Remove ${u.info?.name ?? u.path} from list`} title="Remove from list (the folder is kept)" onClick={() => run(() => forgetUniverse(u.path))}>
                    <Trash2 size={15} aria-hidden="true" />
                  </button>
                </div>
              </li>
            ))}
          </ul>
        </section>

        <div className="start-side">
          <section className="panel">
            <h2>
              <Plus size={16} aria-hidden="true" /> New universe
            </h2>
            <form onSubmit={(e) => e.preventDefault()} className="form">
              <label>
                Folder
                <input ref={newFolder} value={parent} onChange={(e) => setParent(e.target.value)} placeholder="F:\Worlds" />
              </label>
              <label>
                Name
                <input value={name} onChange={(e) => setName(e.target.value)} placeholder="Vael" />
              </label>
              <label>
                Start from
                <select value={template} onChange={(e) => setTemplate(e.target.value)}>
                  <option value="">Blank universe</option>
                  {templates.map((u) => (
                    <option key={u.path} value={u.path}>
                      Structure of {u.info!.name} (types and statuses, no entries)
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Days per year
                <input type="number" min={1} value={yearDays} onChange={(e) => setYearDays(e.target.value)} />
              </label>
              <small>The universe gets its own folder inside this one, named after it. Dates are counted as "year N day D" until real calendars arrive.</small>
              <button type="button" className="primary" onClick={() => run(() => createUniverse(parent, name, template || null, Number(yearDays) || 365))}>
                Create
              </button>
            </form>
          </section>

          <section className="panel">
            <h2>
              <FolderOpen size={16} aria-hidden="true" /> Open a universe folder
            </h2>
            <form onSubmit={(e) => e.preventDefault()} className="form">
              <label>
                Universe folder
                <input ref={oldFolder} value={folder} onChange={(e) => setFolder(e.target.value)} placeholder="F:\Worlds\Vael" />
              </label>
              <button type="button" onClick={() => run(() => openUniverse(folder))}>
                Open folder
              </button>
            </form>
          </section>

          <section className="panel">
            <h2>
              <DatabaseBackup size={16} aria-hidden="true" /> Restore a backup
            </h2>
            <form onSubmit={(e) => e.preventDefault()} className="form">
              <label>
                Backup file
                <input value={archive} onChange={(e) => setArchive(e.target.value)} placeholder="F:\Worlds\Vael\backups\auto-….swsarchive" />
              </label>
              <label>
                Put it in (empty: next to the original)
                <input value={restoreTo} onChange={(e) => setRestoreTo(e.target.value)} placeholder="F:\Worlds" />
              </label>
              <small>The file is checked first, then unpacked into a new folder. Nothing you have is changed.</small>
              <button
                type="button"
                onClick={() => run(() => restoreBackup(archive, restoreTo.trim() || null).then((u) => setNotice(`Restored ${u.name} to ${u.path}`)))}
              >
                Restore
              </button>
            </form>
          </section>
        </div>
      </div>
    </div>
  );
}
