import type { Position } from "./bindings/Position";
import { T } from "./texts";

/** An entry's name for display only. One brought in by an import can be empty; the stand-in is never saved. */
export const named = (name: string) => (name.trim() ? name : T.common.noName);

/** Dates as they were typed, in words; empty if there are none. */
export const when = (from: string, to: string) => (from && to ? T.relationships.span(from, to) : from ? T.relationships.since(from) : to ? T.common.until(to) : "");

/** For sorting by one end of the dates. `open`: an open end comes before all others (-1) or after them (1). */
export const inTime = (a: Position | null, b: Position | null, open: -1 | 1) => (a && b ? Number(a.exact > b.exact) - Number(a.exact < b.exact) : a ? -open : b ? open : 0);

/** A field's value for display: a date as the author typed it, anything unknown as its JSON. */
export function show(v: unknown): string {
  if (typeof v === "string") return v;
  if (!v || typeof v !== "object" || Array.isArray(v)) return JSON.stringify(v);
  const { from, to } = v as { from?: { entered?: string }; to?: { entered?: string } };
  if (!from && !to) return Object.keys(v).some((k) => k !== "from" && k !== "to") ? JSON.stringify(v) : T.common.none;
  const [start, end] = [from, to].map((d) => d?.entered || T.common.none);
  return !to ? start : !from ? T.common.until(end) : T.common.span(start, end);
}
