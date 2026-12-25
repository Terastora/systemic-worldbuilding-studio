import type { FieldDef, Related, RelationshipType } from "./api";
import type { RelationshipsOf } from "./bindings/RelationshipsOf";
import type { SidesPart } from "./bindings/SidesPart";
import { inTime, named, show, when } from "./shown";
import { T } from "./texts";

/** One side of an entry: `of` holds ids of relationships, `text` what was written by hand, by the id of its line. */
export type Side = { name: string; of: string[]; text: Record<string, string> };
export const MOST_SIDES = 4;
const blank: Side = { name: "", of: [], text: {} };

/** The sides a value holds; null if it can't be read, so that nobody writes over it unseen. */
export function sidesIn(value: unknown): Side[] | null {
  if (value === undefined || value === null) return [];
  if (!Array.isArray(value)) return null;
  const sides: Side[] = [];
  for (const v of value) {
    if (!v || typeof v !== "object" || Array.isArray(v)) return null;
    const { name = "", of = [], text = {} } = v as Partial<Side>;
    if (typeof name !== "string" || !Array.isArray(of) || of.some((id) => typeof id !== "string") || !text || typeof text !== "object" || Array.isArray(text) || Object.values(text).some((t) => typeof t !== "string")) return null;
    sides.push({ ...v, name, of, text });
  }
  return sides;
}
/** As they are written on: there are two from the start. */
export const atLeastTwo = (sides: Side[]) => [...sides, blank, blank].slice(0, Math.max(2, sides.length));
/** What is stored; nothing while nothing was said. A third side that is still empty was asked for. */
export const toStore = (sides: Side[]) => (sides.length > 2 || !sides.every(isEmpty) ? sides : undefined);

const isEmpty = (s: Side) => !s.name && !s.of.length && !Object.values(s.text).some(Boolean);
/** Whether removing side `i` changes anything: the last of two comes back empty (`atLeastTwo`). */
export const canRemove = (sides: Side[], i: number) => sides.length > 2 || sides.slice(i).some((s) => !isEmpty(s));

export const sideName = (sides: Side[], i: number) => sides[i].name.trim() || T.sides.nth(i + 1);
/** Puts a relationship on side `to`, or on none. */
export const put = (sides: Side[], id: string, to: number | null) => sides.map((s, i) => ({ ...s, of: [...s.of.filter((x) => x !== id), ...(i === to ? [id] : [])] }));
export const sideOf = (sides: Side[], id: string) => sides.findIndex((s) => s.of.includes(id));

const isDirected = (kinds: RelationshipType[], id: string) => kinds.find((k) => k.id === id)?.directed !== false;
/** The relationships that `from` names, in order of their start. */
export function taken(from: RelationshipsOf | undefined, lines: Related[], kinds: RelationshipType[]): Related[] {
  if (!from) return [];
  const both = !isDirected(kinds, from.kind);
  return lines
    .filter((r) => !r.removed && r.kind === from.kind && (both || r.inverse === from.inverse))
    .sort((a, b) => inTime(a.from_lo, b.from_lo, -1) || inTime(a.to_lo, b.to_lo, 1) || a.other.name.localeCompare(b.other.name, undefined, { numeric: true }));
}

export type Row = { part: SidesPart; cells: Related[][]; left: Related[] };
/** Lines that take the same relationships as one above them, as when a kind lost its direction; with the name of that one. */
export function doubled(parts: SidesPart[], kinds: RelationshipType[]): Map<string, string> {
  const first = new Map<string, string>();
  const again = new Map<string, string>();
  for (const { id, label, from } of parts) {
    if (!from) continue;
    const key = `${from.kind} ${from.inverse && isDirected(kinds, from.kind)}`;
    if (first.has(key)) again.set(id, first.get(key)!);
    else first.set(key, label);
  }
  return again;
}

/** The lines of the field: who stands where. Named on two sides, a relationship counts on the first; so it does in two lines. */
export const rowsOf = (parts: SidesPart[], sides: Side[], lines: Related[], kinds: RelationshipType[]): Row[] => {
  const again = doubled(parts, kinds);
  return parts.map((part) => {
    const all = again.has(part.id) ? [] : taken(part.from, lines, kinds);
    return { part, cells: sides.map((_, i) => all.filter((r) => sideOf(sides, r.id) === i)), left: all.filter((r) => sideOf(sides, r.id) < 0) };
  });
};

/** Runs of the same dates as they were typed. Those without any come first, as they need no heading. */
export function byDates(lines: Related[]): { when: string; lines: Related[] }[] {
  const runs = new Map<string, Related[]>([["", []]]);
  for (const r of lines) runs.set(when(r.from, r.to), [...(runs.get(when(r.from, r.to)) ?? []), r]);
  return [...runs].filter(([, l]) => l.length).map(([when, lines]) => ({ when, lines }));
}

/** Whether a page has something to show for the field. */
export const hasSides = (f: FieldDef, value: unknown, lines: Related[], kinds: RelationshipType[]) =>
  (value !== undefined && value !== null && !(Array.isArray(value) && !value.length)) || (f.parts ?? []).some((p) => taken(p.from, lines, kinds).length > 0);

/** The sides in one line, for the history: names, not ids. `other`: what it is compared with; who is gone from both is left out. */
export function sidesInWords(f: FieldDef, value: unknown, lines: Related[], kinds: RelationshipType[], other?: unknown): string {
  const others = sidesIn(other) ?? [];
  const sides = sidesIn(value);
  if (!sides) return show(value);
  const known = new Map(lines.map((r) => [r.id, r]));
  return sides
    .map((s, i) => {
      const seen = new Set<string>();
      const told = (f.parts ?? []).flatMap((p) => {
        if (!p.from) return s.text[p.id]?.trim() ? [T.sides.said(p.label, s.text[p.id].trim())] : [];
        const both = !isDirected(kinds, p.from.kind);
        const here = s.of.flatMap((id) => known.get(id) ?? []).filter((r) => !seen.has(r.id) && r.kind === p.from!.kind && (both || r.inverse === p.from!.inverse));
        here.forEach((r) => seen.add(r.id));
        return here.length ? [T.sides.said(p.label, here.map((r) => named(r.other.name)).join(", "))] : [];
      });
      // No line shows these any more; without a word they would change unseen.
      const texts = Object.entries(s.text).filter(([id, t]) => t.trim() && !f.parts?.some((p) => p.id === id && !p.from));
      const rest = s.of.filter((id) => !seen.has(id) && (known.has(id) || !others[i]?.of.includes(id)));
      const all = [...told, ...texts.map(([, t]) => t.trim()), ...rest.map((id) => (known.has(id) ? named(known.get(id)!.other.name) : T.sides.goneTie))];
      return all.length ? T.sides.inWords(sideName(sides, i), all.join("; ")) : sideName(sides, i);
    })
    .join(" · ");
}

/** What a right-click on a relationship is told about it, wherever it stands. */
export const lineData = (r: Related, kinds: RelationshipType[], canon: boolean) => {
  const kind = kinds.find((k) => k.id === r.kind);
  return {
    "data-picture": `entry:${r.other.id}`,
    "data-name": r.other.name,
    "data-title": `${r.phrase} ${named(r.other.name)}`,
    "data-kind": r.kind,
    "data-kind-name": kind?.name ?? r.phrase,
    "data-archived": r.other.archived || undefined,
    "data-rel": r.id,
    "data-phrase": r.phrase,
    "data-from": r.from || undefined,
    "data-to": r.to || undefined,
    "data-own": (!canon && r.own_version) || undefined,
    "data-fixed": !!kind?.damaged || undefined,
  };
};
