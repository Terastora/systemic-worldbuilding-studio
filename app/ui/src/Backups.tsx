import { DatabaseBackup, RotateCcw } from "lucide-react";
import { useEffect, useState } from "react";
import { type BackupInfo, backUp, backupsKept, errorMessage, listBackups, restoreBackup, setBackupsKept } from "./api";

/** The open universe's backups (#12): make one, restore one as a new universe, and how many automatic ones to keep. */
export default function Backups({ path }: { path: string }) {
  const [all, setAll] = useState<BackupInfo[]>([]);
  const [folder, setFolder] = useState("");
  const [keep, setKeep] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<{ text: string; bad?: boolean } | null>(null);
  const fail = (err: unknown) => setMessage({ text: errorMessage(err), bad: true });

  const load = () => listBackups(path).then((b) => setAll(b ?? []));
  useEffect(() => {
    load().catch(fail);
    backupsKept().then((n) => setKeep(String(n ?? 3))).catch(fail);
  }, [path]);

  const run = (what: string, action: () => Promise<string>) => {
    if (busy) return;
    setBusy(what);
    setMessage(null);
    action()
      .then((text) => setMessage({ text }))
      .then(load)
      .catch(fail)
      .finally(() => setBusy(null));
  };
  const saveKeep = () => {
    const n = Number(keep);
    if (keep.trim() === "" || !Number.isInteger(n) || n < 0) return setMessage({ text: "The number of backups to keep must be 0 or more.", bad: true });
    setBackupsKept(n).catch(fail);
  };

  return (
    <section className="backups" aria-label="Backups">
      <h2>Backups</h2>
      <form className="backup-form" onSubmit={(e) => e.preventDefault()}>
        <label className="grow">
          Folder (empty: inside this universe's folder)
          <input value={folder} onChange={(e) => setFolder(e.target.value)} placeholder="E:\Backups" />
        </label>
        <button
          type="button"
          className="primary"
          aria-disabled={!!busy}
          onClick={() => run("Backing up…", () => backUp(path, folder.trim() || null).then((b) => `Backed up to ${b.path}`))}
        >
          <DatabaseBackup size={14} aria-hidden="true" /> Back up now
        </button>
      </form>
      {(busy || message) && (
        <p role={message?.bad ? "alert" : "status"} className={message?.bad ? "field-problem" : "path"}>
          {busy ?? message?.text}
        </p>
      )}
      {all.length > 0 && (
        <ul className="backup-list">
          {all.map((b) => (
            <li key={b.path} title={b.path}>
              <span className="grow">
                {b.created_at ? `${b.created_at.slice(0, 16).replace("T", " ")} UTC` : `Can't be read: ${b.path.split(/[\\/]/).pop()}`}
              </span>
              <small>{b.automatic ? "Automatic" : "By hand"}</small>
              <small>{b.bytes < 1e5 ? `${Math.ceil(b.bytes / 1e3)} KB` : `${(b.bytes / 1e6).toFixed(1)} MB`}</small>
              {b.created_at && (
                <button
                  type="button"
                  className="ghost"
                  aria-label={`Restore the backup of ${b.created_at.slice(0, 16).replace("T", " ")} as a new universe`}
                  aria-disabled={!!busy}
                  onClick={() => run("Restoring…", () => restoreBackup(b.path).then((u) => `Restored to ${u.path}. This universe is unchanged; the restored one is on the start page.`))}
                >
                  <RotateCcw size={14} aria-hidden="true" /> Restore as a new universe
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
      <label className="keep">
        Automatic backups to keep, for every universe
        <input type="number" min={0} value={keep} onChange={(e) => setKeep(e.target.value)} onBlur={saveKeep} />
      </label>
      <small>Made when you close the universe or the app, and daily while it stays open, if something changed. 0 turns them off.</small>
    </section>
  );
}
