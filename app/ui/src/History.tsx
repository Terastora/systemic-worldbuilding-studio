import { getSchema } from "@tiptap/core";
import { DOMSerializer, type Node } from "@tiptap/pm/model";
import { ChevronDown, ChevronRight, RotateCcw, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  type Entry,
  entryHistory,
  errorMessage,
  type FieldDef,
  type HistoryInfo,
  historyInfo,
  historyOlderThan,
  type PastEntry,
  pastEntry,
  type RelationshipType,
  type Revision,
  restoreRevision,
  type SavedEntry,
  setHistoryDays,
} from "./api";
import { keepFocus, useDialogFocus } from "./dialog";
import { type Editor, parse } from "./EntryEditor";
import { converter, extensions } from "./markdown";
import { PastPicture } from "./PlacedPicture";
import { named, show } from "./shown";
import { sidesInWords } from "./sideRows";
import { useLines } from "./Sides";
import { T } from "./texts";

/** Saves closer together than this are shown as one line. */
const SITTING = 10 * 60_000;
/** What the core calls the first change of an entry. */
const CREATED = "Created";
const schema = getSchema(extensions);
const markdown = converter(schema);
const serializer = DOMSerializer.fromSchema(schema);

/** Saves (newest first) in runs without a long pause. */
export function sittings(saves: Revision[]): Revision[][] {
  const out: Revision[][] = [];
  for (const save of saves) {
    const last = out.at(-1);
    if (last && Date.parse(last.at(-1)!.changed_at) - Date.parse(save.changed_at) < SITTING) last.push(save);
    else out.push([save]);
  }
  return out;
}

type Part = { change: "same" | "back" | "away"; block: Node };
/** The article's blocks, then and now: which stay, which a restore brings back and which it takes away. */
export function compareTexts(then: string, now: string): Part[] {
  const [a, b] = [then, now].map((text) => {
    const { doc, src } = markdown.load(text);
    return src.map((s, i) => ({ text: s.replace(/\r\n?/g, "\n").trimEnd(), block: doc.child(i) }));
  });
  const part = (change: Part["change"]) => (x: { block: Node }): Part => ({ change, block: x.block });
  let start = 0;
  while (start < a.length && start < b.length && a[start].text === b[start].text) start++;
  let end = 0;
  while (end < a.length - start && end < b.length - start && a[a.length - 1 - end].text === b[b.length - 1 - end].text) end++;
  const x = a.slice(start, a.length - end);
  const y = b.slice(start, b.length - end);
  const middle: Part[] = [];
  let [i, j] = [0, 0];
  // shortcut: a rewrite of thousands of paragraphs is shown as all old, all new; a faster method if anyone meets it.
  if (x.length * y.length <= 4e6) {
    // Longest common run of blocks: common[i][j] counts those from x[i] and y[j] on.
    const common = Array.from({ length: x.length + 1 }, () => new Uint32Array(y.length + 1));
    for (let m = x.length - 1; m >= 0; m--)
      for (let n = y.length - 1; n >= 0; n--) common[m][n] = x[m].text === y[n].text ? common[m + 1][n + 1] + 1 : Math.max(common[m + 1][n], common[m][n + 1]);
    while (i < x.length && j < y.length) {
      if (x[i].text === y[j].text) middle.push(part("same")(x[(j++, i++)]));
      else if (common[i][j + 1] >= common[i + 1][j]) middle.push(part("away")(y[j++]));
      else middle.push(part("back")(x[i++]));
    }
  }
  return [...a.slice(0, start).map(part("same")), ...middle, ...y.slice(j).map(part("away")), ...x.slice(i).map(part("back")), ...a.slice(a.length - end).map(part("same"))];
}

function Block({ part, first }: { part: Part; first: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const [frame, setFrame] = useState<HTMLElement | null>(null);
  useEffect(() => {
    box.current?.replaceChildren(serializer.serializeNode(part.block));
    setFrame(box.current?.querySelector<HTMLElement>("figure[data-asset]") ?? null);
    for (const tick of box.current?.querySelectorAll("input") ?? []) tick.ariaLabel = T.body.task(tick.closest("li")?.textContent ?? "");
  }, [part]);
  return (
    <div className={`past-block ${part.change}${first ? "" : " joined"}`}>
      {first && part.change !== "same" && <span className="past-sign">{part.change === "back" ? T.history.comesBack : T.history.goesAway}</span>}
      <div ref={box} className="doc" />
      {frame && createPortal(<PastPicture sha={frame.dataset.asset!} />, frame)}
    </div>
  );
}

const time = (iso: string) => new Date(iso).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
const day = (iso: string) => {
  const d = new Date(iso);
  const days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(d).setHours(0, 0, 0, 0)) / 864e5);
  if (days === 0 || days === 1) return days ? T.history.yesterday : T.history.today;
  return d.toLocaleDateString([], { weekday: "short", day: "numeric", month: "long", year: d.getFullYear() === new Date().getFullYear() ? undefined : "numeric" });
};

/** An entry's earlier versions: a list of saves, and what restoring the chosen one would change (#10). */
export default function EntryHistory({
  ed,
  now,
  timeline,
  timelineName,
  kinds,
  onClose,
  onRestored,
}: {
  ed: Editor;
  kinds: RelationshipType[];
  now: Entry;
  timeline: string;
  /** Null when there is only one timeline. */
  timelineName: string | null;
  onClose: () => void;
  onRestored: (saved: SavedEntry) => void;
}) {
  const [saves, setSaves] = useState<Revision[] | null>(null);
  const [chosen, setChosen] = useState<number | null>(null);
  const [open, setOpen] = useState<number[]>([]);
  const [past, setPast] = useState<PastEntry | null>(null);
  const [whole, setWhole] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const fail = (err: unknown) => setError(errorMessage(err));

  useDialogFocus(box);
  useEffect(() => {
    let live = true;
    entryHistory(timeline, now.id)
      .then((list) => {
        if (!live) return;
        setSaves(list);
        // The last sitting before this one, or else the save before the last.
        setChosen((sittings(list)[1]?.[0] ?? list[1])?.seq ?? null);
      })
      .catch((err) => live && fail(err));
    return () => {
      live = false;
    };
  }, [timeline, now.id]);
  useEffect(() => {
    if (chosen === null) return;
    let live = true;
    setPast(null);
    setWhole(false);
    setError(null);
    pastEntry(timeline, now.id, chosen)
      .then((p) => live && setPast(p))
      .catch((err) => live && fail(err));
    return () => {
      live = false;
    };
  }, [chosen]);

  // Sides are told by the names of those who stand there.
  const { lines } = useLines(ed.fields, timeline, now.id);
  const text = useMemo(() => (past ? compareTexts(past.body_md, now.body_md) : []), [past, now.body_md]);
  const values = past && (lines || !ed.fields.some((f) => f.kind === "sides")) ? compareValues(past, now, ed, (f, v, other) => sidesInWords(f, v, lines ?? [], kinds, other)) : [];
  const gone = past?.attachments.filter((a) => a.gone && !now.attachments.some((x) => x.sha256 === a.sha256)) ?? [];
  const changed = text.some((p) => p.change !== "same");
  // Unchanged text further than one block from a change is folded.
  const near = (i: number) => [i - 1, i, i + 1].some((k) => text[k] && text[k].change !== "same");
  const restore = () => {
    if (busy || chosen === null || !past) return;
    if (ed.status === "error" || ed.status === "saving" || ed.waiting()) return setError(T.history.unsaved);
    setBusy(true);
    setError(null);
    restoreRevision(timeline, now.id, chosen)
      .then(onRestored)
      .catch((err) => {
        fail(err);
        setBusy(false);
      });
  };
  const line = (save: Revision, label: string, changes: string[]) => (
    <button type="button" className="past-line" aria-pressed={chosen === save.seq} onClick={() => setChosen(save.seq)}>
      <span className="past-time">
        {label}
        {save === saves![0] && <span className="tag">{T.history.now}</span>}
      </span>
      <small>{changes.join(", ")}</small>
    </button>
  );

  return (
    <div
      className="dialog-backdrop"
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
      onKeyDown={(e) => {
        if (e.key === "Escape") onClose();
        keepFocus(e);
      }}
    >
      <div ref={box} className="history-dialog" tabIndex={-1} role="dialog" aria-modal="true" aria-label={T.history.of(named(now.name))}>
        <div className="past-head">
          <h2>{T.history.of(named(now.name))}</h2>
          {timelineName && <span className="muted">{timelineName}</span>}
          <span className="spacer" />
          <button type="button" className="ghost icon" aria-label={T.common.close} title={T.history.closeHow} onClick={onClose}>
            <X size={16} aria-hidden="true" />
          </button>
        </div>
        <nav className="past-list" aria-label={T.history.versions}>
          {saves &&
            sittings(saves).map((run, i, all) => {
              const [last, first] = [run[0], run.at(-1)!];
              const isOpen = open.includes(first.seq);
              const [from, to] = [time(first.changed_at), time(last.changed_at)];
              return (
                <div key={first.seq}>
                  {(i === 0 || day(all[i - 1][0].changed_at) !== day(last.changed_at)) && <h3 className="side-heading">{day(last.changed_at)}</h3>}
                  <div className="past-run">
                    {line(last, from === to ? to : `${from} – ${to}`, [...new Set([...run].reverse().flatMap((s) => s.changes))])}
                    {run.length > 1 && (
                      <button
                        type="button"
                        className="ghost past-more"
                        aria-expanded={isOpen}
                        aria-label={T.history.saves(run.length, from, to)}
                        onClick={() => setOpen((o) => (isOpen ? o.filter((s) => s !== first.seq) : [...o, first.seq]))}
                      >
                        {isOpen ? <ChevronDown size={13} aria-hidden="true" /> : <ChevronRight size={13} aria-hidden="true" />} {run.length}
                      </button>
                    )}
                  </div>
                  {isOpen && (
                    <ul className="past-saves">
                      {run.slice(1).map((s) => (
                        <li key={s.seq}>{line(s, new Date(s.changed_at).toLocaleTimeString(), s.changes)}</li>
                      ))}
                    </ul>
                  )}
                </div>
              );
            })}
        </nav>
        <section className="past-view" tabIndex={0} aria-label={T.history.whatChanges} aria-busy={chosen !== null && !past}>
          {error && <p role="alert" className="field-problem">{error}</p>}
          {saves?.length === 1 && <p className="empty">{saves[0].changes[0] === CREATED ? T.history.unchangedSinceCreated : T.history.unchangedSinceKept}</p>}
          {past && !values.length && !changed && <p className="empty">{chosen === saves?.[0].seq ? T.history.isNow : T.history.sameAsNow}</p>}
          {values.length > 0 && (
            <table className="past-values">
              <thead>
                <tr>
                  <td />
                  <th scope="col">{T.history.now}</th>
                  <th scope="col">{T.history.after}</th>
                </tr>
              </thead>
              <tbody>
                {values.map(([label, is, was]) => (
                  <tr key={label}>
                    <th scope="row">{label}</th>
                    <td className="away">{is || T.common.none}</td>
                    <td className="back">{was || T.common.none}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          {gone.length > 0 && <p className="muted">{T.history.filesGone(gone.map((a) => a.name).join(", "))}</p>}
          {!!past?.worked_out_now?.length && <p className="muted">{T.history.workedOut(past.worked_out_now.join(", "))}</p>}
          {changed && (
            <>
              <div className="past-heading">
                <h3 className="side-heading">{T.history.article}</h3>
                {text.some((_, i) => !near(i)) && (
                  <button type="button" className="ghost" aria-pressed={whole} onClick={() => setWhole(!whole)}>
                    {whole ? T.history.onlyChanges : T.history.whole}
                  </button>
                )}
              </div>
              {text.map((part, i) =>
                whole || near(i) ? <Block key={i} part={part} first={text[i - 1]?.change !== part.change} /> : (i === 0 || near(i - 1)) && <p key={i} className="past-fold">{T.history.unchanged}</p>,
              )}
            </>
          )}
        </section>
        <footer>
          <small>
            {now.own_version
              ? T.history.adds
              : T.history.addsOwn(timelineName)}
            {timelineName && T.history.onlyTimeline(timelineName)}
            {saves?.some((s) => s.changes.includes(T.relationships.change)) && ` ${T.history.relationshipsStay}`}
          </small>
          <button type="button" className="primary" aria-disabled={busy || !past || (!values.length && !changed)} onClick={() => (values.length || changed) && restore()}>
            <RotateCcw size={14} aria-hidden="true" /> {busy ? T.history.restoring : T.history.restoreThis}
          </button>
        </footer>
      </div>
    </div>
  );
}

/** Formatted text in one line: the words of its links, not where they lead. */
const plain = (text: string) => text.replace(/\[((?:\\.|[^\]\\])*)\]\([^)]*\)/g, "$1");

/** What differs besides the article: label, now, then. */
function compareValues(then: PastEntry, now: Entry, ed: Editor, sides: (f: FieldDef, value: unknown, other: unknown) => string): [string, string, string][] {
  const dates = (e: PastEntry | Entry, end: string) => (parse(e.dates_meta)[end] as { entered?: string } | undefined)?.entered ?? "";
  const [was, is] = [parse(then.attributes), parse(now.attributes)];
  const fields = [...new Set([...ed.fields.map((f) => f.key), ...Object.keys(is), ...Object.keys(was)])].map((key): [string, string, string] => {
    const f = ed.fields.find((x) => x.key === key);
    const words = (v: unknown, other?: unknown): string => {
      if (v === undefined || v === null) return "";
      if (f?.kind === "sides") return sides(f, v, other);
      if (Array.isArray(v)) return v.map((x) => words(x)).join(", ");
      if (typeof v === "boolean") return v ? T.common.yes : T.common.no;
      if (f?.kind === "reference" || f?.kind === "reference_list") {
        const to = ed.linked(String(v));
        return to ? named(to.name) : T.entry.goneLink;
      }
      return f?.options.find((o) => o.key === v)?.label ?? plain(show(v));
    };
    return [f?.label ?? key, words(is[key], was[key]), words(was[key], is[key])];
  });
  const list = (names: string[]) => [...names].sort().join(", ");
  const all: [string, string, string][] = [
    [T.common.name, named(now.name), named(then.name)],
    [T.common.summary, now.summary, then.summary],
    [T.common.canonStatus, now.canon_label, then.canon_label],
    [T.common.from, dates(now, "from"), dates(then, "from")],
    [T.common.to, dates(now, "to"), dates(then, "to")],
    ...fields,
    [T.views.boxCaption, plain(now.box_caption), plain(then.box_caption)],
    [T.sources.heading, now.sources, then.sources],
    [T.notes.heading, now.author_notes, then.author_notes],
    [T.history.otherNames, list(now.aliases), list(then.aliases)],
    [T.common.tags, list(now.tags), list(then.tags)],
  ];
  const changed = all.filter(([, a, b]) => a !== b);
  // Compared by what they are: two files can have the same name. What is gone for good stays out.
  const kept = then.attachments.filter((a) => !a.gone || now.attachments.some((x) => x.sha256 === a.sha256));
  const [here, there] = [now.attachments, kept].map((files) => files.map((a) => ({ sha: a.sha256, name: a.name, told: [a.caption, a.in_box && T.files.inBox, a.framing.all && T.adjust.stands(a.framing.all)].filter(Boolean) })));
  const words = (files: typeof here) => files.map(({ name, told }) => (told.length ? `${name} (${told.join("; ")})` : name)).join(", ");
  if (JSON.stringify(here) !== JSON.stringify(there)) changed.push([T.files.change, words(here), words(there)]);
  return changed;
}

/** On the universe's overview: how large the history is and how long it is kept. */
export function HistorySetting() {
  const [info, setInfo] = useState<HistoryInfo | null>(null);
  const [asking, setAsking] = useState<HistoryInfo | null>(null);
  const [message, setMessage] = useState<{ text: string; bad?: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  const fail = (err: unknown) => setMessage({ text: errorMessage(err), bad: true });
  useEffect(() => {
    historyInfo().then((h) => setInfo(h ?? null)).catch(fail);
  }, []);
  if (!info) return message && <p role="alert" className="field-problem">{message.text}</p>;

  const set = (days: number | null, deleted?: HistoryInfo) => {
    if (busy) return;
    setBusy(true);
    setHistoryDays(days)
      .then((h) => {
        setInfo(h);
        setAsking(null);
        setMessage(deleted ? { text: T.history.deleted(deleted.changes, T.common.size(deleted.bytes)) } : null);
      })
      .catch(fail)
      .finally(() => setBusy(false));
  };
  const choose = (value: string) => {
    setMessage(null);
    setAsking(null);
    if (!value) return set(null);
    // Nothing is deleted without a yes.
    historyOlderThan(Number(value))
      .then((old) => (old.changes ? setAsking(old) : set(Number(value))))
      .catch(fail);
  };
  const choices: [number, string][] = [[365, T.history.lastYear], [90, T.history.lastDays(90)], [30, T.history.lastDays(30)]];
  if (info.keep_days && !choices.some(([d]) => d === info.keep_days)) choices.push([info.keep_days, T.history.lastDays(info.keep_days)]);
  return (
    <section className="backups" aria-label={T.common.history}>
      <h2>{T.common.history}</h2>
      <p>{T.history.kept(info.changes, T.common.size(info.bytes))}</p>
      <label className="keep">
        {T.history.keep}
        <select value={asking?.keep_days ?? info.keep_days ?? ""} aria-disabled={busy} onChange={(e) => choose(e.target.value)}>
          <option value="">{T.history.everything}</option>
          {choices.map(([days, label]) => (
            <option key={days} value={days}>{label}</option>
          ))}
        </select>
      </label>
      {asking && (
        <div className="banner notice" role="alert">
          {T.history.deletes(asking.changes, T.common.size(asking.bytes), asking.keep_days)}
          <span className="spacer" />
          <span className="title-actions">
            <button type="button" className="ghost" onClick={() => setAsking(null)}>{T.common.cancel}</button>
            <button type="button" className="primary danger" aria-disabled={busy} onClick={() => set(asking.keep_days, asking)}>{T.history.deleteThem}</button>
          </span>
        </div>
      )}
      {message && <p role={message.bad ? "alert" : "status"} className={message.bad ? "field-problem" : undefined}>{message.text}</p>}
      {info.keep_days && <small>{T.history.deletedOnOpen}</small>}
    </section>
  );
}
