import { Archive, ArchiveRestore, Copy, DatabaseBackup, Eye, FileJson, FolderOpen, Pencil, Plus, SunMoon, Trash2 } from "lucide-react";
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
import UniverseName from "./UniverseName";
import ThemeButton from "./ThemeButton";
import Workspace from "./Workspace";
import { T } from "./texts";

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
  /** The path of the card whose name is being written. */
  const [renaming, setRenaming] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [theme, toggleTheme] = useTheme();
  // A dropped file or web link would otherwise be opened in place of the app. Where text is written, a link is
  // text and goes in; other text drags are left alone. Files go only to a page that takes them (Attachments.tsx).
  useEffect(() => {
    const refuse = (e: DragEvent) => {
      const types = e.dataTransfer?.types;
      if (!types) return;
      const at = e.target instanceof Element ? e.target : (e.target as Node).parentElement;
      const writing = at?.closest("textarea, [contenteditable=true], input:not([type=checkbox], [type=radio], [type=file], [type=button], [type=submit])");
      if (types.includes("Files") && at?.closest("[data-takes-files]")) return;
      if (!types.includes("Files") && !(types.includes("text/uri-list") && !writing)) return;
      e.preventDefault();
      e.stopPropagation();
      e.dataTransfer!.dropEffect = "none";
    };
    const events = ["dragenter", "dragover", "drop"] as const;
    events.forEach((name) => window.addEventListener(name, refuse, true));
    return () => events.forEach((name) => window.removeEventListener(name, refuse, true));
  }, []);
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
    return action()
      .then(refresh)
      .catch((err) => setError(errorMessage(err)));
  };

  const menu = (at: Target, isCard: boolean): MenuItem[][] => {
    const u = isCard && universes.find((x) => `dir:${x.path}` === at.owner);
    const remove = u && { label: T.start.removeKeeps, icon: <Trash2 size={15} aria-hidden="true" />, run: () => run(() => forgetUniverse(u.path)) };
    if (u && !u.info) return [[remove as MenuItem]];
    if (u)
      return [
        [
          { label: T.common.open, icon: <FolderOpen size={15} aria-hidden="true" />, run: () => run(() => openUniverse(u.path)) },
          { label: T.rename.item, icon: <Pencil size={15} aria-hidden="true" />, run: () => setRenaming(u.path) },
          {
            label: T.start.backUpNow,
            icon: <DatabaseBackup size={15} aria-hidden="true" />,
            run: () => run(() => backUp(u.path).then((b) => setNotice(T.start.backedUp(b.path)))),
          },
          { label: T.start.export, icon: <FileJson size={15} aria-hidden="true" />, run: () => run(() => exportUniverse(u.path).then((e) => setNotice(exportedText(e)))) },
          { label: T.start.duplicate, icon: <Copy size={15} aria-hidden="true" />, run: () => run(() => duplicateUniverse(u.path)) },
          u.info?.archived
            ? { label: T.common.unarchive, icon: <ArchiveRestore size={15} aria-hidden="true" />, run: () => run(() => setArchived(u.path, false)) }
            : { label: T.common.archive, icon: <Archive size={15} aria-hidden="true" />, run: () => run(() => setArchived(u.path, true)) },
        ],
        [remove as MenuItem],
      ];
    return [
      [
        { label: T.start.newUniverse, icon: <Plus size={15} aria-hidden="true" />, run: () => newFolder.current?.focus() },
        { label: T.start.openFolder, icon: <FolderOpen size={15} aria-hidden="true" />, run: () => oldFolder.current?.focus() },
      ],
      [
        { label: showArchived ? T.start.hideArchived : T.start.showArchivedOnes, icon: <Eye size={15} aria-hidden="true" />, run: () => setShowArchived(!showArchived) },
        { label: theme === "dark" ? T.common.lightMode : T.common.darkMode, icon: <SunMoon size={15} aria-hidden="true" />, run: toggleTheme },
      ],
    ];
  };

  const templates = universes.filter((u) => u.info && !u.info.archived);

  const status = <p role="status" className="sr-only">{current ? T.start.opened(current.name, current.path) : T.start.noneOpen}</p>;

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
        <Terrain header owner="start" seed="Systemic" zoom={330} />
      </div>
      <header className="start-header">
        <h1>{T.appName}</h1>
        <span className="spacer" />
        <PageMenu page={{ owner: "start", name: T.start.startPage }} top={{ owner: "start", seed: "Systemic", zoom: 330 }} items={menu} reload={universes} onError={setError} />
        <ThemeButton />
      </header>
      {error && <p role="alert" className="banner">{error}</p>}
      {notice && <p role="status" className="banner notice">{notice}</p>}

      <main className="start-grid">
        <section>
          <div className="panel-head">
            <h2>{T.start.yours}</h2>
            <label className="check">
              <input type="checkbox" checked={showArchived} onChange={(e) => setShowArchived(e.target.checked)} /> {T.start.showArchived}
            </label>
          </div>
          {universes.length === 0 && (
            <div className="empty">
              <p className="empty-title">{T.start.first}</p>
              <p>{T.start.firstHow}</p>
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
                // A drag that selects the name can end as a click on the card.
                onClick={u.info && renaming !== u.path ? () => run(() => openUniverse(u.path)) : undefined}
              >
                <Terrain owner={`dir:${u.path}`} seed={u.info?.id ?? u.path} zoom={160} />
                <div className="universe-main">
                  {u.info && renaming === u.path ? (
                    <UniverseName
                      path={u.path}
                      name={u.info.name}
                      onDone={(left, box) => {
                        if (!left) box.closest("li")!.querySelector<HTMLElement>(".primary")!.focus();
                        setRenaming(null);
                        refresh();
                      }}
                    />
                  ) : (
                    <span className="universe-name">{u.info?.name ?? u.path}</span>
                  )}
                  {u.info?.archived && <span className="tag">{T.start.archived}</span>}
                  <small>{u.problem ?? u.path}</small>
                  <small>{T.start.lastOpened(T.common.utc(u.last_opened))}</small>
                </div>
                <div className="universe-actions" onClick={(e) => e.stopPropagation()}>
                  {u.info && (
                    <>
                      <button type="button" className="primary" aria-label={T.start.openNamed(u.info.name)} onClick={() => run(() => openUniverse(u.path))}>
                        {T.common.open}
                      </button>
                      <button type="button" className="ghost icon" aria-label={T.start.duplicateNamed(u.info.name)} title={T.start.duplicate} onClick={() => run(() => duplicateUniverse(u.path))}>
                        <Copy size={15} aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        className="ghost icon"
                        aria-label={(u.info.archived ? T.start.unarchiveNamed : T.start.archiveNamed)(u.info.name)}
                        title={u.info.archived ? T.common.unarchive : T.common.archive}
                        onClick={() => run(() => setArchived(u.path, !u.info!.archived))}
                      >
                        {u.info.archived ? <ArchiveRestore size={15} aria-hidden="true" /> : <Archive size={15} aria-hidden="true" />}
                      </button>
                    </>
                  )}
                  <button type="button" className="ghost icon" aria-label={T.start.removeNamed(u.info?.name ?? u.path)} title={T.start.removeKept} onClick={() => run(() => forgetUniverse(u.path))}>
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
              <Plus size={16} aria-hidden="true" /> {T.start.newUniverse}
            </h2>
            <form onSubmit={(e) => e.preventDefault()} className="form">
              <label>
                {T.start.folder}
                <input ref={newFolder} value={parent} onChange={(e) => setParent(e.target.value)} placeholder={T.start.folderExample} />
              </label>
              <label>
                {T.common.name}
                <input value={name} onChange={(e) => setName(e.target.value)} placeholder={T.start.nameExample} />
              </label>
              <label>
                {T.start.startFrom}
                <select value={template} onChange={(e) => setTemplate(e.target.value)}>
                  <option value="">{T.start.blank}</option>
                  {templates.map((u) => (
                    <option key={u.path} value={u.path}>
                      {T.start.structureOf(u.info!.name)}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                {T.start.yearDays}
                <input type="number" min={1} value={yearDays} onChange={(e) => setYearDays(e.target.value)} />
              </label>
              <small>{T.start.newHow}</small>
              <button type="button" className="primary" onClick={() => run(() => createUniverse(parent, name, template || null, Number(yearDays) || 365))}>
                {T.start.create}
              </button>
            </form>
          </section>

          <section className="panel">
            <h2>
              <FolderOpen size={16} aria-hidden="true" /> {T.start.openFolder}
            </h2>
            <form onSubmit={(e) => e.preventDefault()} className="form">
              <label>
                {T.start.universeFolder}
                <input ref={oldFolder} value={folder} onChange={(e) => setFolder(e.target.value)} placeholder={T.start.universeFolderExample} />
              </label>
              <button type="button" onClick={() => run(() => openUniverse(folder))}>
                {T.start.openIt}
              </button>
            </form>
          </section>

          <section className="panel">
            <h2>
              <DatabaseBackup size={16} aria-hidden="true" /> {T.start.restoreBackup}
            </h2>
            <form onSubmit={(e) => e.preventDefault()} className="form">
              <label>
                {T.start.backupFile}
                <input value={archive} onChange={(e) => setArchive(e.target.value)} placeholder={T.start.backupFileExample} />
              </label>
              <label>
                {T.start.putIn}
                <input value={restoreTo} onChange={(e) => setRestoreTo(e.target.value)} placeholder={T.start.folderExample} />
              </label>
              <small>{T.start.restoreHow}</small>
              <button
                type="button"
                onClick={() => run(() => restoreBackup(archive, restoreTo.trim() || null).then((u) => setNotice(T.start.restored(u.name, u.path))))}
              >
                {T.common.restore}
              </button>
            </form>
          </section>
        </div>
      </main>
    </div>
  );
}
