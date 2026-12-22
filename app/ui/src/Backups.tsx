import { DatabaseBackup, RotateCcw } from "lucide-react";
import { useEffect, useState } from "react";
import { type BackupInfo, backUp, backupsKept, errorMessage, listBackups, restoreBackup, setBackupsKept } from "./api";
import { T } from "./texts";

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
    if (keep.trim() === "" || !Number.isInteger(n) || n < 0) return setMessage({ text: T.backups.badKeep, bad: true });
    setBackupsKept(n).catch(fail);
  };

  return (
    <section className="backups" aria-label={T.backups.backups}>
      <h2>{T.backups.backups}</h2>
      <form className="backup-form" onSubmit={(e) => e.preventDefault()}>
        <label className="grow">
          {T.backups.folder}
          <input value={folder} onChange={(e) => setFolder(e.target.value)} placeholder={T.backups.folderExample} />
        </label>
        <button
          type="button"
          className="primary"
          aria-disabled={!!busy}
          onClick={() => run(T.backups.backingUp, () => backUp(path, folder.trim() || null).then((b) => T.backups.backedUp(b.path)))}
        >
          <DatabaseBackup size={14} aria-hidden="true" /> {T.backups.backUpNow}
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
                {b.created_at ? T.common.utc(b.created_at) : T.backups.unreadable(b.path.split(/[\\/]/).pop())}
              </span>
              <small>{b.automatic ? T.backups.automatic : T.backups.byHand}</small>
              <small>{T.common.size(b.bytes)}</small>
              {b.created_at && (
                <button
                  type="button"
                  className="ghost"
                  aria-label={T.backups.restoreNamed(T.common.utc(b.created_at))}
                  aria-disabled={!!busy}
                  onClick={() => run(T.backups.restoring, () => restoreBackup(b.path).then((u) => T.backups.restored(u.path)))}
                >
                  <RotateCcw size={14} aria-hidden="true" /> {T.backups.restoreAsNew}
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
      <label className="keep">
        {T.backups.keep}
        <input type="number" min={0} value={keep} onChange={(e) => setKeep(e.target.value)} onBlur={saveKeep} />
      </label>
      <small>{T.backups.keepHow}</small>
    </section>
  );
}
