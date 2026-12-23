import { Trash2, ZoomIn } from "lucide-react";
import { type RefObject, useEffect, useImperativeHandle, useRef, useState, useSyncExternalStore } from "react";
import { changes, deleteUnusedFiles, errorMessage, type UnusedFile, type UnusedFiles as Info, unusedFiles } from "./api";
import { FILE, type FileActions, Paper } from "./Attachments";
import { keepFocus, useDialogFocus } from "./dialog";
import Print from "./Print";
import { T } from "./texts";
import Viewer from "./Viewer";

const SHOWN = 5;
const drawn = (f: UnusedFile) => /\.(png|jpg|webp|gif)$/.test(f.file);
const shaOf = (f: UnusedFile) => f.file.split(".")[0];
const day = (iso: string) => new Date(iso).toLocaleDateString([], { dateStyle: "long" });
const lastUse = (f: UnusedFile) =>
  f.file.endsWith(".tmp") ? T.unused.cutOff : !f.used_until ? T.unused.unknown : f.last_used_in ? T.unused.lastIn(f.last_used_in, day(f.used_until)) : T.unused.last(day(f.used_until));

/** On the universe's overview: files that nothing shows any more, and deleting those the author picks. */
export default function UnusedFiles({ actions }: { actions: RefObject<FileActions | null> }) {
  const [info, setInfo] = useState<Info | null>(null);
  const [picked, setPicked] = useState<string[]>([]);
  const [asking, setAsking] = useState<UnusedFile[] | null>(null);
  const [viewing, setViewing] = useState<string | null>(null);
  const [message, setMessage] = useState<{ text: string; bad?: boolean } | null>(null);
  const section = useRef<HTMLElement>(null);
  // The rows, and perhaps the button that asked, are gone with the files.
  const deleted = useRef(false);
  useEffect(() => {
    if (asking || !deleted.current) return;
    deleted.current = false;
    section.current?.focus();
  }, [asking]);
  // Another page picture, or a file added or removed meanwhile, changes what is unused.
  const done = useSyncExternalStore(changes.subscribe, changes.done);
  useEffect(() => {
    let live = true;
    unusedFiles()
      .then((u) => live && setInfo(u ?? null))
      .catch((err) => live && setMessage({ text: errorMessage(err), bad: true }));
    return () => {
      live = false;
    };
  }, [done]);
  // A half-stored copy has no name but its number.
  const files = (info?.files ?? []).map((f) => (f.file.endsWith(".tmp") ? { ...f, name: T.unused.unfinished } : f));
  const chosen = files.filter((f) => picked.includes(f.file));
  const pictures = files.filter(drawn).map((f) => ({ sha256: shaOf(f), name: f.name, caption: "", file: f.file }));
  useImperativeHandle(actions, () => ({
    menu: (file) => {
      const f = files.find((x) => x.file === file);
      if (!f) return [];
      const all = picked.includes(file) ? chosen : [f];
      return [
        drawn(f) && !viewing ? [{ label: T.files.view, icon: <ZoomIn size={15} aria-hidden="true" />, run: () => setViewing(shaOf(f)) }] : [],
        [{ label: T.unused.deleteThese(all.length), icon: <Trash2 size={15} aria-hidden="true" />, run: () => (setViewing(null), setAsking(all)) }],
      ];
    },
  }));
  if (!files.length && !message) return null;
  return (
    <section ref={section} tabIndex={-1} className="backups" aria-label={T.unused.title}>
      <h2>{T.unused.title}</h2>
      {info && files.length > 0 && <p>{T.unused.how(info.count, T.common.size(info.bytes))}</p>}
      {message && (
        <p role={message.bad ? "alert" : "status"} className={message.bad ? "field-problem" : undefined}>
          {message.text}
        </p>
      )}
      {files.length > 0 && (
        <>
          <ul className="papers wide">
            {files.map((f) => (
              <li key={f.file} className={picked.includes(f.file) ? "on" : undefined} data-picture={FILE + f.file} data-name={f.name} data-bare>
                <input
                  type="checkbox"
                  aria-label={T.unused.pick(f.name)}
                  checked={picked.includes(f.file)}
                  onChange={(e) => setPicked(e.target.checked ? [...picked, f.file] : picked.filter((x) => x !== f.file))}
                />
                {drawn(f) ? (
                  <button type="button" className="paper seen" aria-label={T.files.viewNamed(f.name)} onClick={() => setViewing(shaOf(f))}>
                    <Print sha={shaOf(f)} />
                  </button>
                ) : (
                  <Paper kind={f.kind} />
                )}
                <span className="what">
                  <strong>{f.name}</strong>
                  <span className="was">{lastUse(f)}</span>
                </span>
                <small>
                  {drawn(f) && `${f.kind} · `}
                  {T.common.size(f.bytes)}
                </small>
              </li>
            ))}
          </ul>
          <div>
            <button type="button" className="ghost danger" aria-disabled={!chosen.length} onClick={() => chosen.length && setAsking(chosen)}>
              <Trash2 size={14} aria-hidden="true" /> {T.unused.deleteThese(chosen.length)}
            </button>
          </div>
        </>
      )}
      {viewing && <Viewer pictures={pictures} start={viewing} mark={(p) => FILE + pictures.find((x) => x.sha256 === p.sha256)!.file} onClose={() => setViewing(null)} />}
      {asking && (
        <Ask
          files={asking}
          onClose={() => setAsking(null)}
          onDeleted={() => {
            setMessage({ text: T.unused.deleted(asking.length, T.common.size(asking.reduce((n, f) => n + f.bytes, 0))) });
            setPicked((all) => all.filter((x) => !asking.some((f) => f.file === x)));
            setAsking(null);
            deleted.current = true;
          }}
        />
      )}
    </section>
  );
}

function Ask({ files, onClose, onDeleted }: { files: UnusedFile[]; onClose: () => void; onDeleted: () => void }) {
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const cancel = useRef<HTMLButtonElement>(null);
  useDialogFocus(cancel);
  const title = T.unused.ask(files.length);
  return (
    <div
      className="dialog-backdrop"
      onKeyDown={(e) => {
        if (e.key === "Escape") onClose();
        keepFocus(e);
      }}
    >
      <div className="dialog" role="dialog" aria-modal="true" aria-label={title}>
        <h2>{title}</h2>
        <ul>
          {files.slice(0, SHOWN).map((f) => (
            <li key={f.file}>{f.name}</li>
          ))}
          {files.length > SHOWN && <li>{T.entryFiles.more(files.length - SHOWN)}</li>}
        </ul>
        <p>{T.unused.askHow}</p>
        {error && <p role="alert" className="field-problem">{error}</p>}
        <div className="row">
          <button type="button" ref={cancel} className="ghost" onClick={onClose}>
            {error ? T.common.close : T.common.cancel}
          </button>
          <button
            type="button"
            className="primary danger"
            aria-disabled={busy}
            onClick={() => {
              if (busy) return;
              setBusy(true);
              setError(null);
              deleteUnusedFiles(files.map((f) => f.file))
                .then(onDeleted)
                .catch((err) => setError(errorMessage(err)))
                .finally(() => setBusy(false));
            }}
          >
            {T.common.delete}
          </button>
        </div>
      </div>
    </div>
  );
}
