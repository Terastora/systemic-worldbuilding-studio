import { useEffect, useState } from "react";
import { createUniverse, errorMessage, onCoreEvent, openUniverse } from "./api";
import { useTheme } from "./theme";

export default function App() {
  const [path, setPath] = useState("");
  const [name, setName] = useState("");
  const [status, setStatus] = useState("No universe open");
  const [error, setError] = useState<string | null>(null);
  const [theme, toggleTheme] = useTheme();

  // Status is driven only by core events, proving changes reach the UI without polling.
  useEffect(() => {
    const unlisten = onCoreEvent((e) => {
      if (e.type === "UniverseOpened") setStatus(`Open: ${e.name} (${e.path})`);
    });
    return () => void unlisten.then((stop) => stop());
  }, []);

  const run = (action: () => Promise<unknown>) => {
    setError(null);
    action().catch((err) => setError(errorMessage(err)));
  };

  return (
    <main style={{ maxWidth: 640, margin: "0 auto", padding: "2rem 1rem" }}>
      <header style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: "1rem" }}>
        <h1>Systemic Worldbuilding Studio</h1>
        <button type="button" onClick={toggleTheme}>
          {theme === "dark" ? "Light mode" : "Dark mode"}
        </button>
      </header>
      <form onSubmit={(e) => e.preventDefault()} style={{ display: "grid", gap: "0.75rem" }}>
        <label>
          Folder
          <input value={path} onChange={(e) => setPath(e.target.value)} placeholder="F:\Worlds" style={{ display: "block", width: "100%" }} />
        </label>
        <label>
          Name (for a new universe)
          <input value={name} onChange={(e) => setName(e.target.value)} style={{ display: "block", width: "100%" }} />
        </label>
        <small>
          Create: a new universe gets its own folder inside this one, named after it. Open: choose the universe's own
          folder.
        </small>
        <div style={{ display: "flex", gap: "0.5rem" }}>
          <button type="button" onClick={() => run(() => createUniverse(path, name))}>Create</button>
          <button type="button" onClick={() => run(() => openUniverse(path))}>Open</button>
        </div>
      </form>
      <p role="status">{status}</p>
      {error && <p role="alert">{error}</p>}
    </main>
  );
}
