import { useEffect, useRef, useState } from "react";
import { chronology, errorMessage, type Moment, type RelationshipType } from "./api";
import type { Editor } from "./EntryEditor";
import { named } from "./shown";
import { lineData } from "./sideRows";
import { T } from "./texts";

/** What a right-click on one of the entry's own dates is told: the id of its box. */
export const MOMENT = "moment:";
/** More lines than this wait until they are asked for. */
const MOST = 12;

type Props = {
  ed: Editor;
  /** Changes when something has been done elsewhere that may change what is said here. */
  revision: number;
  /** Not a branch. */
  canon: boolean;
  kinds: RelationshipType[];
  onOpen: (e: { id: string; name: string }) => void;
};

/** What happened to the entry in its world, as the core tells it from its dates and those of its relationships (#19). */
export default function Chronology({ ed, revision, canon, kinds, onOpen }: Props) {
  const entry = ed.draft!;
  const [moments, setMoments] = useState<Moment[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [all, setAll] = useState(false);
  const list = useRef<HTMLOListElement>(null);
  useEffect(() => {
    let live = true;
    chronology(ed.timeline, entry.id)
      .then((m) => live && (setMoments(m ?? []), setError(null)))
      .catch((err) => live && setError(errorMessage(err)));
    return () => void (live = false);
  }, [ed.timeline, entry.id, revision, ed.saves]);
  if (!moments.length && !error) return null;

  const more = () => {
    setAll(true);
    // The button goes: on to the first line it stood for.
    requestAnimationFrame(() => list.current?.children[MOST]?.querySelector<HTMLElement>("button, b")?.focus());
  };
  const line = (m: Moment, i: number) => {
    const r = m.line;
    const what = r ? r.phrase : m.field ? m.label : named(entry.name);
    const end = m.end === "begins" ? T.chronology.begins : m.end === "ends" ? T.chronology.ends : r || m.field ? "" : T.chronology.oneDay;
    const kind = r && kinds.find((k) => k.id === r.kind);
    const marks = [
      m.side && <small key="side">{T.chronology.side(m.side)}</small>,
      r && r.canon_status !== entry.canon_status && (
        <span key="canon" className="tag">
          {ed.statuses.find((s) => s.key === r.canon_status)?.label ?? r.canon_status}
        </span>
      ),
      r?.claimed_by && <small key="claim">{T.relationships.claimedBy(named(r.claimed_by.name))}</small>,
      r?.other.archived && <small key="archived">{T.relationships.archived}</small>,
    ];
    const about = r
      ? lineData(r, kinds, canon)
      : { "data-picture": `${MOMENT}${m.field ? `field-${m.field}` : "date"}-${m.end === "ends" ? "to" : "from"}`, "data-name": what, "data-bare": true };
    return (
      <li key={i} className={m.unread ? "unread" : m.unsure ? "unsure" : undefined} {...about}>
        <span className="chron-when">{m.when}</span>
        <span className="happened">
          {r && r.other.id !== entry.id ? (
            <>
              {what}{" "}
              <button type="button" className="link" onClick={() => onOpen(r.other)}>
                {named(r.other.name)}
              </button>
            </>
          ) : (
            // Reachable by keyboard, for the line's menu.
            <b tabIndex={0}>{r ? `${what} ${named(r.other.name)}` : what}</b>
          )}
          {end && <em> {end}</em>}
          {marks.map((mark, n) => mark && <span key={n}> {mark}</span>)}
          {(m.unread || m.backwards) && <span className="field-problem">{m.unread ? T.chronology.unread : T.chronology.backwards}</span>}
        </span>
        <small className="chron-from">{r ? (kind?.name ?? "") : T.chronology.own}</small>
      </li>
    );
  };
  return (
    <section className="chron" aria-label={T.chronology.heading} data-part>
      <h2>{T.chronology.heading}</h2>
      {error && <p role="alert" className="banner">{error}</p>}
      <ol ref={list}>{(all ? moments : moments.slice(0, MOST)).map(line)}</ol>
      {!all && moments.length > MOST && (
        <button type="button" className="ghost" onClick={more}>
          {T.chronology.all(moments.length)}
        </button>
      )}
    </section>
  );
}
