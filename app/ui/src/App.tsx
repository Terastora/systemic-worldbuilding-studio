import { useCallback, useEffect, useState } from "react";
import {
  closeUniverse,
  createUniverse,
  duplicateUniverse,
  errorMessage,
  forgetUniverse,
  listUniverses,
  onCoreEvent,
  openUniverse,
  setArchived,
  type UniverseInfo,
  type UniverseSummary,
} from "./api";
import { useTheme } from "./theme";

export default function App() {
  const [current, setCurrent] = useState<UniverseInfo | null>(null);
  const [universes, setUniverses] = useState<UniverseSummary[]>([]);
  const [showArchived, setShowArchived] = useState(false);
  const [parent, setParent] = useState("");
  const [name, setName] = useState("");
  const [template, setTemplate] = useState("");
  const [folder, setFolder] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [theme, toggleTheme] = useTheme();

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

  const run = (action: () => Promise<unknown>) => {
    setError(null);
    action()
      .then(refresh)
      .catch((err) => setError(errorMessage(err)));
  };

  const templates = universes.filter((u) => u.info && !u.info.archived);

  return (
    <main style={{ maxWidth: 720, margin: "0 auto", padding: "2rem 1rem" }}>
      <header style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: "1rem" }}>
        <h1>Systemic Worldbuilding Studio</h1>
        <button type="button" onClick={toggleTheme}>
          {theme === "dark" ? "Light mode" : "Dark mode"}
        </button>
      </header>

      <p role="status">{current ? `Open: ${current.name} (${current.path})` : "No universe open"}</p>
      {error && <p role="alert">{error}</p>}

      {current ? (
        <section>
          <h2>{current.name}</h2>
          <p>Entities arrive with the encyclopedia work (issues #8 and #9).</p>
          <button type="button" onClick={() => run(closeUniverse)}>
            Close universe
          </button>
        </section>
      ) : (
        <>
          <section>
            <div style={{ display: "flex", alignItems: "baseline", justifyContent: "space-between" }}>
              <h2>Universes</h2>
              <label>
                <input type="checkbox" checked={showArchived} onChange={(e) => setShowArchived(e.target.checked)} /> Show
                archived
              </label>
            </div>
            {universes.length === 0 && <p>No recent universes yet. Create one below, or open a universe folder.</p>}
            <ul style={{ listStyle: "none", padding: 0, display: "grid", gap: "0.5rem" }}>
              {universes.map((u) => (
                <li key={u.path} className="universe-row">
                  <div>
                    <strong>{u.info?.name ?? u.path}</strong> {u.info?.archived && <em>Archived</em>}
                    <div>
                      <small>
                        {u.problem ?? u.path} · last opened {u.last_opened.replace("T", " ").replace("Z", " UTC")}
                      </small>
                    </div>
                  </div>
                  <div style={{ display: "flex", flexWrap: "wrap", gap: "0.25rem" }}>
                    {u.info && (
                      <>
                        <button type="button" aria-label={`Open ${u.info.name}`} onClick={() => run(() => openUniverse(u.path))}>
                          Open
                        </button>
                        <button type="button" aria-label={`Duplicate ${u.info.name}`} onClick={() => run(() => duplicateUniverse(u.path))}>
                          Duplicate
                        </button>
                        <button
                          type="button"
                          aria-label={`${u.info.archived ? "Unarchive" : "Archive"} ${u.info.name}`}
                          onClick={() => run(() => setArchived(u.path, !u.info!.archived))}
                        >
                          {u.info.archived ? "Unarchive" : "Archive"}
                        </button>
                      </>
                    )}
                    <button type="button" aria-label={`Remove ${u.info?.name ?? u.path} from list`} onClick={() => run(() => forgetUniverse(u.path))}>
                      Remove from list
                    </button>
                  </div>
                </li>
              ))}
            </ul>
          </section>

          <section>
            <h2>New universe</h2>
            <form onSubmit={(e) => e.preventDefault()} style={{ display: "grid", gap: "0.75rem" }}>
              <label>
                Folder
                <input value={parent} onChange={(e) => setParent(e.target.value)} placeholder="F:\Worlds" style={{ display: "block", width: "100%" }} />
              </label>
              <label>
                Name
                <input value={name} onChange={(e) => setName(e.target.value)} style={{ display: "block", width: "100%" }} />
              </label>
              <label>
                Start from
                <select value={template} onChange={(e) => setTemplate(e.target.value)} style={{ display: "block", width: "100%" }}>
                  <option value="">Blank universe</option>
                  {templates.map((u) => (
                    <option key={u.path} value={u.path}>
                      Structure of {u.info!.name} (types and statuses, no entries)
                    </option>
                  ))}
                </select>
              </label>
              <small>The new universe gets its own folder inside this one, named after it.</small>
              <div>
                <button type="button" onClick={() => run(() => createUniverse(parent, name, template || null))}>
                  Create
                </button>
              </div>
            </form>
          </section>

          <section>
            <h2>Open a universe folder</h2>
            <form onSubmit={(e) => e.preventDefault()} style={{ display: "flex", gap: "0.5rem", alignItems: "end" }}>
              <label style={{ flex: 1 }}>
                Universe folder
                <input value={folder} onChange={(e) => setFolder(e.target.value)} placeholder="F:\Worlds\Vael" style={{ display: "block", width: "100%" }} />
              </label>
              <button type="button" onClick={() => run(() => openUniverse(folder))}>
                Open folder
              </button>
            </form>
          </section>
        </>
      )}
    </main>
  );
}
