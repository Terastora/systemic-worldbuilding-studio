import { useEffect, useRef, useState } from "react";
import { type EntryFiles as Info, entryFiles, errorMessage, onCoreEvent, setEntryFiles } from "./api";
import { T } from "./texts";

const SHOWN = 5;
const when = (iso: string) => {
  const d = new Date(iso);
  return d.toDateString() === new Date().toDateString()
    ? d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
    : d.toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
};

/** On the universe's overview: the copy of its entries as text files, and whether it is kept. */
export default function EntryFiles() {
  const [info, setInfo] = useState<Info | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const last = useRef(0);
  /** Shows the answer, unless a later question has been asked. */
  const show = (answer: Promise<Info>) => {
    const n = ++last.current;
    answer
      .then((i) => {
        if (n !== last.current) return;
        setInfo(i ?? null);
        setProblem(null);
      })
      .catch((err) => setProblem(errorMessage(err)));
  };
  useEffect(() => {
    show(entryFiles());
    const unlisten = onCoreEvent((e) => {
      if (e.type === "EntryFilesChanged") show(entryFiles());
    });
    return () => void unlisten.then((stop) => stop());
  }, []);
  if (!info) return problem && <p role="alert" className="field-problem">{problem}</p>;

  const { report, ended_at, stopped } = info;
  const name = (file: string) => (info.path.includes("\\") ? file.replaceAll("/", "\\") : file);
  const current = !!report && !info.writing && !info.waiting && !report.skipped.length;
  const state = !info.on
    ? T.entryFiles.off
    : info.writing
      ? T.entryFiles.writing
      : !report || !ended_at
        ? T.entryFiles.soon
        : current
          ? T.entryFiles.upToDate(when(ended_at), report.entries)
          : T.entryFiles.written(when(ended_at), report.entries, info.waiting);
  const changed = report?.left_alone ?? [];
  const skipped = report?.skipped ?? [];
  return (
    <section className="backups" aria-label={T.entryFiles.title}>
      <h2>{T.entryFiles.title}</h2>
      <small>{T.entryFiles.how}</small>
      <label className="check">
        <input type="checkbox" checked={info.on} onChange={(e) => show(setEntryFiles(e.target.checked))} />
        {T.entryFiles.keep}
      </label>
      {problem && <p role="alert" className="field-problem">{problem}</p>}
      <p className="path">{info.path}</p>
      {stopped && !info.writing ? (
        <p role="alert" className="field-problem">{T.entryFiles.stopped(stopped)}</p>
      ) : (
        <p role="status" className={current ? "up-to-date" : undefined}>{state}</p>
      )}
      {changed.length > 0 && (
        <p className="left-alone">
          {T.entryFiles.changed(changed.length)}{" "}
          {changed.slice(0, SHOWN).map((file, i) => (
            <span key={file}>
              {i > 0 && ", "}
              <b>{name(file)}</b>
            </span>
          ))}
          {changed.length > SHOWN && ` ${T.entryFiles.more(changed.length - SHOWN)}`}. {T.entryFiles.beside}
        </p>
      )}
      {skipped.length > 0 && (
        <div className="left-alone">
          <p>{T.entryFiles.skipped(skipped.length)}</p>
          <ul>
            {skipped.slice(0, SHOWN).map(({ file, why }) => (
              <li key={file}>
                <b>{name(file)}</b>: {why}
              </li>
            ))}
            {skipped.length > SHOWN && <li>{T.entryFiles.more(skipped.length - SHOWN)}</li>}
          </ul>
        </div>
      )}
    </section>
  );
}
