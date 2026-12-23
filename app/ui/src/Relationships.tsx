import { Network, Pencil, Trash2, Unlink } from "lucide-react";
import { type Ref, useEffect, useImperativeHandle, useRef, useState } from "react";
import { type Category, errorMessage, inheritRelationship, type Related, type RelationshipPatch, type RelationshipType, relationships, removeRelationship } from "./api";
import AddRelationship, { type Phrase } from "./AddRelationship";
import { type Editor, parse } from "./EntryEditor";
import { Sentence } from "./RelationshipEdit";
import { named, show, when } from "./shown";
import { isStep, Marks } from "./Strength";
import Terrain from "./Terrain";
import { T } from "./texts";

/** An entry was dragged here from the folders. */
export const ENTRY_DROPPED = "sws:entry-dropped";

/** What the right-click menu of a line can ask for. */
export type RelationshipActions = { edit: (id: string) => void; addLike: (id: string) => void; add: () => void; remove: (id: string) => void; inherit: (id: string) => void };

type Props = {
  timeline: string;
  /** The page's entry, with its editor: a line is edited and saved as the entry is. */
  ed: Editor;
  /** Changes when something has been done elsewhere that may change what is said here. */
  revision: number;
  /** Not a branch: there is no parent timeline to go back to. */
  canon: boolean;
  kinds: RelationshipType[];
  types: Category[];
  onOpen: (e: { id: string; name: string }) => void;
  /** Something was added, removed or brought back; `made`: with a new entry. */
  onChanged: (made?: boolean) => void;
  onRemoved: (words: string) => void;
  /** Opens the page of a kind. */
  onKind: (id: string, name: string) => void;
  onSay: (words: string) => void;
  /** Shows them as a chart. */
  onTies: () => void;
  actions?: Ref<RelationshipActions>;
};

/** A kind's own fields, as far as the line has values; damaged text shows none. */
function values(r: Related, kind: RelationshipType | undefined): string[] {
  let data: Record<string, unknown>;
  try {
    data = JSON.parse(r.metadata) ?? {};
  } catch {
    return [];
  }
  return (kind?.fields ?? []).flatMap((f) => {
    const v = data[f.key];
    if (v === undefined || v === null || v === "") return [];
    const words = typeof v === "boolean" ? (v ? T.common.yes : T.common.no) : (f.options.find((o) => o.key === v)?.label ?? show(v));
    return [T.relationships.value(f.label, words)];
  });
}

const dated = (r: Related) => r.from_lo !== null || r.from_hi !== null || r.to_lo !== null || r.to_hi !== null;

/** A line's dates in years, from the core's bounds, and in full, as the author typed them. */
function dates(r: Related, yearDays: number): { short: string; full: string } {
  const year = (t: number) => Math.floor(t / yearDays);
  const years = (lo: number | null, hi: number | null, typed: string) => {
    if (lo === null || hi === null) return typed;
    return year(lo) === year(hi) ? String(year(lo)) : T.relationships.either(year(lo), year(hi));
  };
  // Both in one year: the years alone would not tell them apart.
  const oneYear = r.from_hi !== null && r.to_lo !== null && year(r.from_hi) >= year(r.to_lo);
  const from = (oneYear && r.from) || years(r.from_lo, r.from_hi, r.from);
  const to = (oneYear && r.to) || years(r.to_lo, r.to_hi, r.to);
  const short = from && to ? T.common.span(from, to) : from ? T.relationships.since(from) : to ? T.common.until(to) : "";
  return { short, full: when(r.from, r.to) || short };
}

/** One scale for a block's bars. An open end gets room beyond the known dates, so that its bar shows however late it starts. */
function scaleOf(lines: Related[], yearDays: number) {
  const bounds = lines.flatMap((r) => [r.from_lo, r.from_hi, r.to_lo, r.to_hi]).filter((t): t is number => t !== null);
  const first = Math.min(...bounds);
  const last = Math.max(...bounds);
  const openStart = lines.some((r) => dated(r) && r.from_lo === null);
  const openEnd = lines.some((r) => dated(r) && r.to_hi === null);
  const room = Math.max(yearDays, (last - first) * 0.15);
  const min = openStart ? first - room : first;
  const max = openEnd ? last + room : last;
  const at = (t: number) => (max > min ? ((t - min) / (max - min)) * 100 : 0);
  return {
    left: openStart ? T.relationships.earlier : String(Math.floor(first / yearDays)),
    right: openEnd ? T.relationships.noEnd : String(Math.floor(last / yearDays)),
    bar: (r: Related) => {
      const start = at(r.from_lo ?? min);
      return {
        style: { left: `${start}%`, width: `${Math.max(0, at(r.to_hi ?? max) - start)}%` },
        className: [
          (r.claimed_by || r.canon_status === "disputed") && "claim",
          r.from_lo === null ? "open-start" : r.from_lo !== r.from_hi && "from-unsure",
          r.to_hi === null ? "open-end" : r.to_lo !== r.to_hi && "to-unsure",
        ]
          .filter(Boolean)
          .join(" "),
      };
    },
  };
}

/** Under an entry's article: how it belongs together with others (#21). */
export default function Relationships({ timeline, ed, revision, canon, kinds, types, onOpen, onChanged, onRemoved, onKind, onSay, onTies, actions }: Props) {
  const entry = ed.draft!;
  const { editing, statuses, yearDays } = ed;
  const [lines, setLines] = useState<Related[]>([]);
  const [error, setError] = useState<string | null>(null);
  /** The line that is open for editing. */
  const [open, setOpen] = useState<string | null>(null);
  /** What the line for a new one starts with; `n` counts how often it was asked for. */
  const [adding, setAdding] = useState<{ preset: Phrase | null; dropped: { id: string; name: string } | null; n: number }>({ preset: null, dropped: null, n: 0 });
  const [refused, setRefused] = useState<{ id: string; message: string } | null>(null);
  const section = useRef<HTMLElement>(null);
  /** Where the focus goes as soon as it is there. */
  const want = useRef<string | null>(null);
  // Only for the render that follows: a place that isn't there then must not take the focus later.
  useEffect(() => {
    const at = want.current;
    want.current = null;
    if (at) section.current?.querySelector<HTMLElement>(at)?.focus();
  });
  const latest = useRef({ lines, open });
  latest.current = { lines, open };
  /** The line whose unsaved words the author was told of. */
  const warned = useRef<string | null>(null);
  useEffect(() => {
    let live = true;
    relationships(timeline, entry.id)
      .then((r) => {
        if (!live) return;
        // Undo can take lines away, the open one among them.
        const here = new Set(r?.filter((l) => !l.removed).map((l) => l.id));
        const lost = latest.current.lines.filter((l) => !l.removed && !here.has(l.id)).map((l) => l.id);
        lost.forEach(ed.forget);
        if (latest.current.open && lost.includes(latest.current.open)) {
          if (section.current?.querySelector(".rel.open")?.contains(document.activeElement)) want.current = "[data-do], .rel-add";
          setOpen(null);
        }
        // What is still being typed stands over what was stored.
        setLines((r ?? []).map((l) => ({ ...l, ...ed.typed(l.id) })));
        // Opened from elsewhere before there were any lines: only now is there a box for the focus.
        if (latest.current.open && !latest.current.lines.length) want.current = "[data-first]";
        setError(null);
      })
      .catch((err) => live && setError(errorMessage(err)));
    return () => {
      live = false;
    };
  }, [timeline, entry.id, revision, ed.saves]);
  useEffect(() => {
    if (editing) return;
    setOpen(null);
    setAdding({ preset: null, dropped: null, n: 0 });
    setRefused(null);
  }, [editing]);

  const rowOf = (id: string) => `[data-rel="${id}"]`;
  const startEditing = () => {
    ed.setEditing(true);
    setRefused(null);
  };
  const edit = (id: string) => {
    startEditing();
    setOpen(id);
    want.current = "[data-first]";
  };
  const add = (preset: Phrase | null, dropped: { id: string; name: string } | null = null) => {
    startEditing();
    setOpen(null);
    setAdding((a) => ({ preset, dropped, n: a.n + 1 }));
  };
  /** New ones being saved: a drop must not take their line away. */
  const saving = useRef(0);
  // An entry let go over this section (Folders.tsx).
  const drop = useRef<(e: Event) => void>(undefined);
  drop.current = (e) => {
    const { id, name } = (e as CustomEvent<{ id: string; name: string }>).detail;
    if (!saving.current && !entry.archived && id !== entry.id) add(null, { id, name });
  };
  useEffect(() => {
    const on = (e: Event) => drop.current!(e);
    window.addEventListener(ENTRY_DROPPED, on);
    return () => window.removeEventListener(ENTRY_DROPPED, on);
  }, []);
  const close = () => {
    if (open) want.current = `${rowOf(open)} [data-do]`;
    setOpen(null);
    void ed.flush();
  };
  const change = (id: string, patch: RelationshipPatch) => {
    warned.current = null;
    setLines((all) => all.map((l) => (l.id === id ? { ...l, ...patch } : l)));
    ed.changeRelationship(id, patch);
  };
  /** Removes, or goes back to the parent timeline's version; what was typed is saved first. */
  const act = async (id: string, doIt: () => Promise<unknown>, done: () => void) => {
    setRefused(null);
    try {
      await ed.flush();
      // What couldn't be saved would go with the line: said once, and a second press goes ahead.
      if (Object.keys(ed.typed(id)).length && warned.current !== id) {
        warned.current = id;
        setRefused({ id, message: T.relationships.unsaved });
        return;
      }
      warned.current = null;
      // Nothing can be typed into a line that is going.
      if (latest.current.open === id) {
        want.current = `${rowOf(id)} [data-do]`;
        setOpen(null);
      }
      await doIt();
      ed.forget(id);
      done();
    } catch (err) {
      setRefused({ id, message: errorMessage(err) });
    }
  };
  const remove = (id: string) => {
    const r = lines.find((l) => l.id === id);
    if (!r) return;
    const rows = [...(section.current?.querySelectorAll<HTMLElement>(".rel") ?? [])];
    const at = rows.findIndex((li) => li.dataset.rel === id);
    const next = [...rows.slice(at + 1), ...rows.slice(0, at).reverse()].find((li) => !li.classList.contains("open"));
    void act(id, () => removeRelationship(timeline, id), () => {
      // At once, so that the focus goes to a row that stays; a branch gets its "not here" line with the next read.
      setLines((all) => all.filter((l) => l.id !== id));
      want.current = next ? `${rowOf(next.dataset.rel!)} ${editing ? "[data-do]" : "[data-open]"}` : ".rel-add";
      onChanged();
      onRemoved(T.relationships.removed(`${named(entry.name)} ${r.phrase} ${named(r.other.name)}`));
    });
  };
  const inherit = (id: string) => void act(id, () => inheritRelationship(timeline, id), () => onChanged());
  useImperativeHandle(actions, () => ({
    edit,
    addLike: (id) => {
      const r = lines.find((l) => l.id === id);
      // A kind that is the same from both sides is offered from one side only.
      if (r) add({ kind: r.kind, inverse: r.inverse && !!kinds.find((k) => k.id === r.kind)?.directed });
    },
    add: () => add(null),
    remove,
    inherit,
  }));

  const held = useRef<{ open: string; lines: Related[] } | null>(null);
  if (!lines.length && !error && !editing) return null;

  // While a line is open nothing moves: every line is placed as it was when that one was opened.
  if (open === null) held.current = null;
  else if (held.current?.open !== open) held.current = { open, lines };
  else held.current.lines = [...held.current.lines, ...lines.filter((l) => !held.current!.lines.some((h) => h.id === l.id))];
  const place = (r: Related) => held.current?.lines.find((h) => h.id === r.id) ?? r;

  // One group for each phrase; a kind that is the same from both sides comes from the core in two runs.
  const groups = new Map<string, Related[]>();
  for (const r of lines) if (!r.removed) groups.set(place(r).phrase, [...(groups.get(place(r).phrase) ?? []), r]);
  for (const g of groups.values()) g.sort((a, b) => (place(a).from_lo ?? -Infinity) - (place(b).from_lo ?? -Infinity) || a.other.name.localeCompare(b.other.name));
  const canonLabel = (key: string) => statuses.find((s) => s.key === key)?.label ?? key;

  // Three or more dated lines get a block of their own, with bars; the rest share one list.
  const inBlock = (group: Related[]) => group.filter((r) => dated(place(r))).length >= 3;
  const blocks = [...groups].filter(([, group]) => inBlock(group));
  const plain = [...groups].filter(([, group]) => !inBlock(group));
  const gone = lines.filter((r) => r.removed);
  const states = [...new Set(lines.map((l) => l.status).filter(Boolean))];
  /** A kind's words from this entry's side, as the core words one that hasn't ended. */
  const reads = (k: RelationshipType, inverse: boolean) => {
    const side = inverse && k.directed ? "inverse" : "forward";
    const by = k.wording.by_field;
    const field = by && ed.fields.find((f) => f.id === by.field);
    const value = field && parse(entry.attributes)[field.key];
    return (typeof value === "string" && by!.words[value]?.[side]) || k[`${side}_label`];
  };
  // In the list a type is written only to tell two of one name apart.
  const ids = new Map<string, Set<string>>();
  for (const r of lines) ids.set(r.other.name, (ids.get(r.other.name) ?? new Set()).add(r.other.id));

  /** One row. `type`: whether it is written; `bar`: of a block, whose marks stand under the name. */
  const line = (r: Related, type: "written" | "said" | "counted", scale?: ReturnType<typeof scaleOf>) => {
    const kind = kinds.find((k) => k.id === r.kind);
    const name = named(r.other.name);
    if (editing && open === r.id)
      return (
        <li key={r.id} className="rel open" data-rel={r.id}>
          <Sentence
            line={r}
            entryName={entry.name}
            kind={kind}
            statuses={statuses}
            states={states}
            yearDays={yearDays}
            refusal={refused?.id === r.id ? refused.message : ed.refusal(r.id)}
            onChange={(patch) => change(r.id, patch)}
            onLeave={() => void ed.flush()}
            onRemove={() => remove(r.id)}
            onClose={close}
            onInherit={!canon && r.own_version ? () => inherit(r.id) : undefined}
          />
        </li>
      );
    const refusal = refused?.id === r.id ? refused.message : ed.refusal(r.id);
    const { short, full } = dates(r, yearDays);
    const marks = [
      r.status && <small key="status">{r.status}</small>,
      isStep(r.strength) && (
        <small key="strength" className="rel-strength" title={T.relationships.strengthName}>
          <Marks n={r.strength} /> {T.relationships.strengths[r.strength - 1]}
        </small>
      ),
      r.canon_status !== entry.canon_status && (
        <span key="canon" className="tag">
          {canonLabel(r.canon_status)}
        </span>
      ),
      r.other.archived && <small key="archived">{T.relationships.archived}</small>,
    ].filter(Boolean);
    const notes = [
      r.claimed_by && T.relationships.claimedBy(named(r.claimed_by.name)),
      r.notes,
      r.source && T.relationships.source(r.source),
      r.strength !== null && !isStep(r.strength) && T.relationships.strength(r.strength),
      ...values(r, kind),
    ].filter(Boolean) as string[];
    const title = type === "said" ? r.other.type_name : undefined;
    return (
      <li
        key={r.id}
        className={`rel${r.other.archived ? " archived" : ""}`}
        data-picture={`entry:${r.other.id}`}
        data-name={r.other.name}
        data-title={`${r.phrase} ${name}`}
        data-kind={r.kind}
        data-kind-name={kind?.name ?? r.phrase}
        data-archived={r.other.archived || undefined}
        data-rel={r.id}
        data-phrase={r.phrase}
        data-own={(!canon && r.own_version) || undefined}
        data-fixed={!!kind?.damaged || undefined}
      >
        <span className="seal">
          <Terrain owner={`entry:${r.other.id}`} seed={r.other.id} zoom={60} round />
        </span>
        <span className="rel-name">
          {r.other.id === entry.id ? (
            // Reachable by keyboard, for the line's menu.
            <b tabIndex={0}>{name}</b>
          ) : (
            <button type="button" data-open title={title} onClick={() => onOpen(r.other)}>
              {name}
            </button>
          )}
          {type === "written" && <small className="rel-type">{r.other.type_name}</small>}
          {type === "said" && <span className="sr-only">{r.other.type_name}</span>}
          {!scale && marks}
        </span>
        {scale && dated(r) && (
          <span className="track" aria-hidden="true">
            <b {...scale.bar(r)} />
          </span>
        )}
        {/* The full dates show on pointing and on focus, and are what a screen reader hears. */}
        {short && (
          <span className="rel-when" title={full} tabIndex={full === short ? undefined : 0}>
            {full === short ? (
              short
            ) : (
              <>
                <span aria-hidden="true">{short}</span>
                <span className="rel-full">{full}</span>
              </>
            )}
          </span>
        )}
        {((scale && marks.length > 0) || notes.length > 0) && (
          <p className="rel-note">
            {scale && marks}
            {notes.map((n, i) => (
              <span key={i}>{n} </span>
            ))}
          </p>
        )}
        {r.problems.map((p, i) => (
          <p key={i} className="field-problem">
            {p.message}
          </p>
        ))}
        {refusal && <p role="alert" className="field-problem">{refusal}</p>}
        {editing && (
          <span className="rel-do">
            {!kind?.damaged && (
              <button type="button" data-do className="ghost icon" aria-label={T.relationships.editLine(`${r.phrase} ${name}`)} title={T.relationships.editThis} onClick={() => edit(r.id)}>
                <Pencil size={14} aria-hidden="true" />
              </button>
            )}
            <button type="button" data-do className="ghost icon" aria-label={T.relationships.removeLine(`${r.phrase} ${name}`)} title={T.relationships.removeThis} onClick={(e) => e.detail > 1 || remove(r.id)}>
              <Trash2 size={14} aria-hidden="true" />
            </button>
          </span>
        )}
      </li>
    );
  };

  const withPlain = plain.length > 0 || gone.length > 0 || (editing && !blocks.length);
  /** In the first heading, whichever that is. */
  const asChart = lines.some((l) => !l.removed) && (
    <button type="button" className="ghost rel-chart" onClick={onTies}>
      <Network size={14} aria-hidden="true" /> {T.ties.asChart}
    </button>
  );

  return (
    <section ref={section} className={`rels${editing ? " editing" : ""}`} aria-label={T.relationships.heading} data-part>
      {error && <p role="alert" className="banner">{error}</p>}
      {withPlain && (
        <div className="rel-plain">
          <header>
            <h2>{T.relationships.heading}</h2>
            {asChart}
          </header>
          {plain.map(([phrase, group]) => (
            <div key={phrase} className="rel-group">
              <h3>{phrase}</h3>
              <ul>{group.map((r) => line(r, ids.get(r.other.name)!.size > 1 ? "written" : "said"))}</ul>
            </div>
          ))}
          {gone.map((r) => (
            <ul key={r.id} className="rel-gone">
              <li className="gone-here">
                <Unlink size={15} aria-hidden="true" />
                <s>
                  {r.phrase} {named(r.other.name)}
                </s>
                <small>{T.relationships.gone}</small>
                {editing && (
                  <button type="button" className="ghost" aria-label={T.relationships.bringBackLine(`${r.phrase} ${named(r.other.name)}`)} onClick={() => inherit(r.id)}>
                    {T.relationships.bringBack}
                  </button>
                )}
                {refused?.id === r.id && <span role="alert" className="field-problem">{refused.message}</span>}
              </li>
            </ul>
          ))}
        </div>
      )}
      {blocks.map(([phrase, group], i) => {
        const scale = scaleOf(group, yearDays);
        const types = new Set(group.map((r) => r.other.type_name));
        const many = new Set(group.map((r) => r.other.id)).size;
        return (
          <div key={phrase} className="rel-block">
            <header>
              <h2>{phrase}</h2>
              <small>{types.size === 1 ? T.relationships.of(many, group[0].other.type_name) : T.common.count(many)}</small>
              {i === 0 && !withPlain && asChart}
            </header>
            <div className="rel-table">
              <div className="axis" aria-hidden="true">
                <span>{scale.left}</span>
                <span>{scale.right}</span>
              </div>
              <ul>{group.map((r) => line(r, types.size === 1 ? "counted" : "written", scale))}</ul>
            </div>
          </div>
        );
      })}
      {editing && (
        <AddRelationship
          key={adding.n}
          timeline={timeline}
          entry={entry}
          types={types}
          kinds={kinds}
          preset={adding.preset}
          dropped={adding.dropped}
          wanted={adding.n > 0}
          example={!lines.length}
          reads={reads}
          flush={ed.flush}
          onMade={() => onChanged(true)}
          onAdded={(added) => {
            setLines((all) => [...all, added]);
            onChanged();
          }}
          onEdit={edit}
          onKind={onKind}
          onSaving={(on) => void (saving.current += on ? 1 : -1)}
          onSay={onSay}
        />
      )}
    </section>
  );
}
