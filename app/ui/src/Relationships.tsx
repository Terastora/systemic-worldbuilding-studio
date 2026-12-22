import { Unlink } from "lucide-react";
import { useEffect, useState } from "react";
import { type CanonStatus, type Entry, errorMessage, type Related, type RelationshipType, relationships } from "./api";
import { named, show } from "./shown";
import Terrain from "./Terrain";
import { T } from "./texts";

type Props = {
  timeline: string;
  entry: Entry;
  /** Changes when something has been saved that may change what is said here. */
  version: string;
  statuses: CanonStatus[];
  yearDays: number;
  kinds: RelationshipType[];
  onOpen: (e: { id: string; name: string }) => void;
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
  const full = r.from && r.to ? T.relationships.span(r.from, r.to) : r.from ? T.relationships.since(r.from) : r.to ? T.common.until(r.to) : short;
  return { short, full };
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
export default function Relationships({ timeline, entry, version, statuses, yearDays, kinds, onOpen }: Props) {
  const [lines, setLines] = useState<Related[]>([]);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    relationships(timeline, entry.id)
      .then((r) => {
        if (!live) return;
        setLines(r ?? []);
        setError(null);
      })
      .catch((err) => live && setError(errorMessage(err)));
    return () => {
      live = false;
    };
  }, [timeline, entry.id, version]);

  if (!lines.length && !error) return null;
  // One group for each phrase; a kind that is the same from both sides comes from the core in two runs.
  const groups = new Map<string, Related[]>();
  for (const r of lines) if (!r.removed) groups.set(r.phrase, [...(groups.get(r.phrase) ?? []), r]);
  for (const g of groups.values()) g.sort((a, b) => (a.from_lo ?? -Infinity) - (b.from_lo ?? -Infinity) || a.other.name.localeCompare(b.other.name));
  const canon = (key: string) => statuses.find((s) => s.key === key)?.label ?? key;

  // Three or more dated lines get a block of their own, with bars; the rest share one list.
  const blocks = [...groups].filter(([, group]) => group.filter(dated).length >= 3);
  const plain = [...groups].filter(([, group]) => group.filter(dated).length < 3);
  const gone = lines.filter((r) => r.removed);
  // In the list a type is written only to tell two of one name apart.
  const ids = new Map<string, Set<string>>();
  for (const r of lines) ids.set(r.other.name, (ids.get(r.other.name) ?? new Set()).add(r.other.id));

  /** One row. `type`: whether it is written; `bar`: of a block, whose marks stand under the name. */
  const line = (r: Related, type: "written" | "said" | "counted", scale?: ReturnType<typeof scaleOf>) => {
    const kind = kinds.find((k) => k.id === r.kind);
    const name = named(r.other.name);
    const { short, full } = dates(r, yearDays);
    const marks = [
      r.status && <small key="status">{r.status}</small>,
      r.canon_status !== entry.canon_status && (
        <span key="canon" className="tag">
          {canon(r.canon_status)}
        </span>
      ),
      r.other.archived && <small key="archived">{T.relationships.archived}</small>,
    ].filter(Boolean);
    const notes = [
      r.claimed_by && T.relationships.claimedBy(named(r.claimed_by.name)),
      r.notes,
      r.source && T.relationships.source(r.source),
      r.strength !== null && T.relationships.strength(r.strength),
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
      >
        <span className="seal">
          <Terrain owner={`entry:${r.other.id}`} seed={r.other.id} zoom={60} />
        </span>
        <span className="rel-name">
          {r.other.id === entry.id ? (
            <b>{name}</b>
          ) : (
            <button type="button" title={title} onClick={() => onOpen(r.other)}>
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
      </li>
    );
  };

  return (
    <section className="rels" aria-label={T.relationships.heading}>
      {error && <p role="alert" className="banner">{error}</p>}
      {(plain.length > 0 || gone.length > 0) && (
        <div className="rel-plain">
          <header>
            <h2>{T.relationships.heading}</h2>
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
              </li>
            </ul>
          ))}
        </div>
      )}
      {blocks.map(([phrase, group]) => {
        const scale = scaleOf(group, yearDays);
        const types = new Set(group.map((r) => r.other.type_name));
        const many = new Set(group.map((r) => r.other.id)).size;
        return (
          <div key={phrase} className="rel-block">
            <header>
              <h2>{phrase}</h2>
              <small>{types.size === 1 ? T.relationships.of(many, group[0].other.type_name) : T.common.count(many)}</small>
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
    </section>
  );
}
