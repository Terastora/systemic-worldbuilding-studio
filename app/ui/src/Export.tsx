import { FileJson } from "lucide-react";
import { useState } from "react";
import { errorMessage, exportedText, exportUniverse } from "./api";
import { T } from "./texts";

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
    <section className="backups" aria-label={T.export.export}>
      <h2>{T.export.export}</h2>
      <small>{T.export.how}</small>
      <label className="check">
        <input type="checkbox" checked={history} onChange={(e) => setHistory(e.target.checked)} />
        {T.export.withHistory}
      </label>
      <form className="backup-form" onSubmit={(e) => e.preventDefault()}>
        <label className="grow">
          {T.export.folder}
          <input value={folder} onChange={(e) => setFolder(e.target.value)} placeholder={T.export.folderExample} />
        </label>
        <button type="button" className="ghost" aria-disabled={busy} onClick={run}>
          <FileJson size={14} aria-hidden="true" /> {T.export.export}
        </button>
      </form>
      {(busy || message) && (
        <p role={message?.bad ? "alert" : "status"} className={message?.bad ? "field-problem" : "path"}>
          {busy ? T.export.exporting : message?.text}
        </p>
      )}
    </section>
  );
}
