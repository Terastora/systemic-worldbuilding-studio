import { ArrowDown, ArrowUp, Plus, Trash2 } from "lucide-react";
import { useEffect, useRef } from "react";
import type { FieldDef, RelationshipType } from "./api";
import type { RelationshipsOf } from "./bindings/RelationshipsOf";
import type { SidesPart } from "./bindings/SidesPart";
import { doubled } from "./sideRows";
import { T } from "./texts";

export const newPart = (): SidesPart => ({ id: crypto.randomUUID(), label: "", by_dates: false });

/** Whether a field takes something from a kind of relationship that is gone. Until the kinds are known none is. */
export const missing = (f: FieldDef, kinds: RelationshipType[]) =>
  kinds.length > 0 && [f.kind === "relationships" ? f.from : undefined, ...(f.kind === "sides" ? (f.parts ?? []) : []).map((p) => p.from)].some((from) => from && !kinds.some((k) => k.id === from.kind));

type Settings = { field: FieldDef; kinds: RelationshipType[]; /** The type and those above it. */ family: string[]; onChange: (patch: Partial<FieldDef>) => void };

const idOf = (from: RelationshipsOf) => `${from.kind} ${from.inverse}`;
/** A kind of relationship and its end, in words: what the others do to the entry. `none`: what stands for no kind. */
function KindSelect({ from, none, kinds, family, used = [], label, onChange }: { from?: RelationshipsOf; none: string; kinds: RelationshipType[]; family: string[]; used?: RelationshipsOf[]; label: string; onChange: (from: RelationshipsOf | undefined) => void }) {
  const all = kinds
    .filter((k) => !k.damaged)
    .flatMap((k) =>
      [true, false].slice(k.directed ? 0 : 1).map((inverse) => {
        const allowed = inverse ? k.allowed_target_types : k.allowed_source_types;
        return { from: { kind: k.id, inverse }, reads: T.sides.who(inverse || !k.directed ? k.forward_label : k.inverse_label), fits: !allowed.length || allowed.some((t) => family.includes(t)) };
      }),
    );
  // A kind that has become the same from both sides has one end left.
  const now = from && (all.find((o) => idOf(o.from) === idOf(from)) ?? all.find((o) => o.from.kind === from.kind));
  const taken = new Set(used.map(idOf));
  const options = (list: typeof all) =>
    list.map((o) => (
      <option key={idOf(o.from)} value={idOf(o.from)} disabled={o !== now && taken.has(idOf(o.from))}>
        {o.reads}
      </option>
    ));
  const others = all.filter((o) => !o.fits);
  return (
    <select aria-label={label} value={from ? (now ? idOf(now.from) : "gone") : ""} onChange={(e) => onChange(all.find((o) => idOf(o.from) === e.target.value)?.from)}>
      <option value="">{none}</option>
      {from && !now && (
        <option value="gone" disabled>
          {T.sides.missing}
        </option>
      )}
      {options(all.filter((o) => o.fits))}
      {others.length > 0 && <optgroup label={T.sides.otherKinds}>{options(others)}</optgroup>}
    </select>
  );
}

/** Of a row of relationships: which ones. */
export function KindSettings({ field, kinds, family, onChange }: Settings) {
  return (
    <>
      <label>
        {T.sides.which}
        <KindSelect label={T.sides.which} from={field.from} none={T.sides.choose} kinds={kinds} family={family} onChange={(from) => onChange({ from })} />
      </label>
      {missing(field, kinds) && <p role="status" className="field-problem">{T.sides.missingHow}</p>}
      <p className="muted">{kinds.length ? T.sides.rowHow : T.sides.noKinds}</p>
    </>
  );
}

/** Of a field of sides: its lines, and in plain words what they are for. */
export function SidesSettings({ field, kinds, family, onChange }: Settings) {
  const parts = field.parts ?? [];
  const again = doubled(parts, kinds);
  const box = useRef<HTMLFieldSetElement>(null);
  /** Where the focus goes once the line is there or gone. */
  const want = useRef<number | null>(null);
  useEffect(() => {
    if (want.current === null) return;
    const names = box.current!.querySelectorAll<HTMLElement>("input[data-needed]");
    (names[Math.min(want.current, names.length - 1)] ?? box.current!.querySelector<HTMLElement>("[data-add]"))?.focus();
    want.current = null;
  });
  const set = (parts: SidesPart[]) => onChange({ parts });
  const edit = (i: number, patch: Partial<SidesPart>) => set(parts.map((p, j) => (j === i ? { ...p, ...patch } : p)));
  const move = (i: number, by: number) => {
    if (!parts[i + by]) return;
    const next = [...parts];
    [next[i], next[i + by]] = [next[i + by], next[i]];
    set(next);
  };
  const add = () => {
    want.current = parts.length;
    set([...parts, newPart()]);
  };
  return (
    <fieldset ref={box} className="side-parts">
      <legend>{T.sides.question}</legend>
      <p className="muted">{T.sides.how}</p>
      <ul>
        {parts.map((p, i) => {
          const line = p.label.trim() || T.sides.lineExample(i);
          const gone = missing({ ...field, parts: [p] }, kinds);
          return (
            <li key={p.id}>
              <input data-needed aria-label={T.sides.lineName(i + 1)} placeholder={T.sides.lineExample(i)} value={p.label} onChange={(e) => edit(i, { label: e.target.value })} />
              <KindSelect label={T.sides.lineFrom(i + 1)} from={p.from} none={T.sides.byHand} kinds={kinds} family={family} used={parts.flatMap((x) => x.from ?? [])} onChange={(from) => edit(i, { from, by_dates: !!from && p.by_dates })} />
              {p.from ? (
                <label className="check">
                  <input type="checkbox" checked={p.by_dates} onChange={(e) => edit(i, { by_dates: e.target.checked })} /> {T.sides.byDates}
                </label>
              ) : (
                <small className="muted">{T.sides.onEach}</small>
              )}
              <span className="part-do">
                <button type="button" className="ghost icon" aria-label={T.type.moveUp(line)} aria-disabled={i === 0} onClick={() => move(i, -1)}>
                  <ArrowUp size={13} aria-hidden="true" />
                </button>
                <button type="button" className="ghost icon" aria-label={T.type.moveDown(line)} aria-disabled={i === parts.length - 1} onClick={() => move(i, 1)}>
                  <ArrowDown size={13} aria-hidden="true" />
                </button>
                <button type="button" className="ghost icon" aria-label={T.sides.removeLine(line)} title={T.sides.removeLine(line)} onClick={() => ((want.current = i), set(parts.filter((_, j) => j !== i)))}>
                  <Trash2 size={13} aria-hidden="true" />
                </button>
              </span>
              {gone && <p role="status" className="field-problem">{T.sides.missingHow}</p>}
              {again.has(p.id) && <p role="status" className="field-problem">{T.sides.double(again.get(p.id)!)}</p>}
            </li>
          );
        })}
      </ul>
      <button type="button" data-add className="ghost" onClick={add}>
        <Plus size={14} aria-hidden="true" /> {T.sides.addLine}
      </button>
      {!kinds.length && <p className="muted">{T.sides.noKinds}</p>}
      <p className="side-tip">{T.sides.tip}</p>
    </fieldset>
  );
}
