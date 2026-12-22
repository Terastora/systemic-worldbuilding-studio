import { FileJson } from "lucide-react";
import { useState } from "react";
import { errorMessage, exportedText, exportUniverse } from "./api";

/** Takes everything out of the open universe in an open format (#13). */
export default function Export({ path }: { path: string }) {
  const [folder, setFolder] = useState("");
  const [history, setHistory] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<{ text: string; bad?: boolean } | null>(null);
  const run = () => {
    if (busy) return;
    setBusy(true);
    setMessage(null);
    exportUniverse(path, folder.trim() || null, history)
      .then((e) => setMessage({ text: exportedText(e), bad: e.missing > 0 }))
      .catch((err) => setMessage({ text: errorMessage(err), bad: true }))
      .finally(() => setBusy(false));
  };
  return (
    <section className="backups" aria-label="Export">
      <h2>Export</h2>
      <small>Everything in this universe as one readable JSON file, with the pictures beside it, for use in other programs. To keep a copy for this app, make a backup instead.</small>
      <label className="check">
        <input type="checkbox" checked={history} onChange={(e) => setHistory(e.target.checked)} />
        Include the change history. It also holds text, tags and pictures you have taken away.
      </label>
      <form className="backup-form" onSubmit={(e) => e.preventDefault()}>
        <label className="grow">
          Export folder (empty: inside this universe's folder)
          <input value={folder} onChange={(e) => setFolder(e.target.value)} placeholder="E:\Exports" />
        </label>
        <button type="button" className="ghost" aria-disabled={busy} onClick={run}>
          <FileJson size={14} aria-hidden="true" /> Export
        </button>
      </form>
      {(busy || message) && (
        <p role={message?.bad ? "alert" : "status"} className={message?.bad ? "field-problem" : "path"}>
          {busy ? "Exporting…" : message?.text}
        </p>
      )}
    </section>
  );
}
