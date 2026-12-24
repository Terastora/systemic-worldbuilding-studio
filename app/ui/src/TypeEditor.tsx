import { ArrowDown, ArrowUp, Calculator, Check, Copy, Heading, ListChecks, Lock, Pencil, Plus, RotateCcw, SquareFunction, Trash2 } from "lucide-react";
import { Fragment, type ReactNode, type RefObject, useEffect, useMemo, useRef, useState } from "react";
import {
  applyTypeChange,
  type Category,
  type ChangeOp,
  type Entry,
  deleteType,
  errorMessage,
  type FieldDef,
  type FieldKind,
  getEntry,
  getType,
  listEntries,
  previewTypeChange,
  renameType,
  setTypeParent,
  type TypeInfo,
  withNewKey,
  type RelationshipType,
} from "./api";
import type { Calculation } from "./bindings/Calculation";
import type { WordsByField } from "./bindings/WordsByField";
import { CalculationSettings, useTried } from "./Calculation";
import { FieldValue, linkedIn } from "./EntryEditor";
import { RelationshipRow, Sides, useLines } from "./Sides";
import { KindSettings, missing, newPart, SidesSettings } from "./SidesSettings";
import FactBox, { type Group, grouped } from "./FactBox";
import type { MenuItem } from "./pictures";
import { chosenOf } from "./recipes";
import { named } from "./shown";
import { doubled, hasSides, taken } from "./sideRows";
import { T } from "./texts";

/** Same shape the core accepts for keys: lowercase letters, digits and _, starting with a letter. */
export function keyFrom(label: string): string {
  let k = label
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "");
  if (!/^[a-z]/.test(k)) k = `f_${k}`.replace(/_+$/, "");
  return k.slice(0, 63);
}

export const unique = (base: string, taken: Set<string>) => {
  let k = base;
  for (let n = 2; taken.has(k); n++) k = `${base}_${n}`;
  return k;
};

/** A line of a type's list: a field, or the heading that the fields below it stand under. */
type HeadingLine = { id: string; heading: string };
export type Line = FieldDef | HeadingLine;
const isHeading = (l: Line): l is HeadingLine => "heading" in l;
const newHeading = (heading: string): HeadingLine => ({ id: crypto.randomUUID(), heading });
/** The list as the fact box shows it: what has no heading first, and each heading once. */
export const linesOf = (fields: FieldDef[]): Line[] => grouped(fields).flatMap((g) => [...(g.name ? [newHeading(g.name)] : []), ...g.fields]);
/** The fields, each knowing its heading. A heading without a name counts for nothing, and one without fields is gone. */
export function fieldsOf(lines: Line[]): FieldDef[] {
  let heading = "";
  return lines.flatMap((l) => {
    if (isHeading(l)) heading = l.heading.trim() || heading;
    if (isHeading(l)) return [];
    const { group: _, ...field } = l;
    return [heading ? { ...field, group: heading } : field];
  });
}
/** The headings that won't be kept as they are. */
const unkept = (lines: Line[]) => new Set(lines.filter((l, i) => isHeading(l) && (!l.heading.trim() || !lines[i + 1] || isHeading(lines[i + 1]))).map((l) => l.id));

/** What a page's editor holds unsaved. The workspace keeps one for each open page, so leaving it loses nothing. */
export type Keep = {
  kind?: RelationshipType;
  fields?: Line[];
  /** The schema version the kept fields were made from. */
  version?: number;
  handKeys: Set<string>;
  /** The field that is open in a type's editor. */
  selected?: string | null;
  /** A kind's typed words, by the field they depend on. */
  words: Record<string, WordsByField["words"]>;
};
export const newKeep = (): Keep => ({ handKeys: new Set(), words: {} });

/** The right-click menu of a field in the list, by its id. */
export type FieldMenu = (id: string) => MenuItem[][];
export const FIELD = "field:";
/** Before the name of an inherited heading, in place of a field's id. */
const GROUP = "group:";

type Props = {
  keep?: Keep;
  menu?: RefObject<FieldMenu | null>;
  /** Opens the editor of another type, at one of its fields. */
  onEditType?: (typeId: string, name: string, field: string) => void;
  typeId: string;
  timeline: string;
  types: Category[];
  kinds?: RelationshipType[];
  /** `before`: the fields as they were, if they changed. */
  onChanged: (info: TypeInfo, before?: FieldDef[]) => void;
  onDeleted: () => void;
};

const none: RelationshipType[] = [];
/** Direction C: field list, the selected field's settings, and a live infobox preview. */
export default function TypeEditor({ typeId, timeline, types, kinds = none, onChanged, onDeleted, keep: kept, menu, onEditType }: Props) {
  const [keep] = useState(() => kept ?? newKeep());
  const [info, setInfo] = useState<TypeInfo | null>(null);
  const [lines, setLines] = useState<Line[]>([]);
  const draft = useMemo(() => fieldsOf(lines), [lines]);
  const [name, setName] = useState("");
  const [selected, setSelected] = useState<string | null>(keep.selected ?? null);
  keep.selected = selected;
  const [review, setReview] = useState<{ of: string; ops: ChangeOp[] } | null>(null);
  const [firstId, setFirstId] = useState<string>();
  const [picked, setPicked] = useState<string>();
  const [sample, setSample] = useState<{ entry: Entry; values: Record<string, unknown> } | null>(null);
  /** Whether a calculation is shown as text, where that isn't the way it was made. */
  const [writing, setWriting] = useState<Record<string, boolean>>({});
  const [error, setError] = useState<string | null>(null);
  const banner = useRef<HTMLParagraphElement>(null);
  useShownError(error, banner);
  const fail = (err: unknown) => setError(errorMessage(err));
  const addRef = useRef<HTMLButtonElement>(null);
  // A preview that arrives after further typing is about something else.
  const latest = useRef(draft);
  latest.current = draft;
  /** The new key that is on its way into the calculations; false if it was refused. */
  const keyed = useRef<Promise<boolean> | null>(null);

  const load = (t: TypeInfo) => {
    setInfo(t);
    setLines(keep.fields && keep.version === t.schema_version ? keep.fields : linesOf(t.fields));
    setName(t.name);
    setReview(null);
  };
  useEffect(() => {
    getType(typeId).then(load).catch(fail);
  }, [typeId]);
  // The preview's sample entry; reloaded after each applied change, since keys may have moved.
  const version = info?.schema_version;
  const field = draft.find((f) => f.id === selected) ?? null;
  const tried = useTried(timeline, typeId, info, draft, field);
  const at = picked ?? tried?.examples[0]?.id ?? firstId;
  useEffect(() => {
    listEntries(timeline, typeId)
      .then((list) => setFirstId(list?.[0]?.id))
      .catch(() => {});
  }, [typeId, timeline, version]);
  useEffect(() => {
    if (!at) return;
    let live = true;
    getEntry(timeline, at)
      .then((entry) => live && entry && setSample({ entry, values: JSON.parse(entry.attributes) }))
      .catch(() => {}); // a damaged sample just leaves the preview empty
    return () => {
      live = false;
    };
  }, [at, timeline, version]);

  const { lines: related } = useLines([...(info?.inherited.map((i) => i.field) ?? []), ...draft], timeline, sample?.entry.id, version ?? 0);

  useEffect(() => {
    if (!info) return;
    keep.fields = isSame(draft, info) ? undefined : lines;
    keep.version = info.schema_version;
  }, [info, lines]);

  if (!info) return error ? <p role="alert" className="banner">{error}</p> : null;

  const saved = new Map(info.fields.map((f) => [f.id, f]));
  const dirty = !isSame(draft, info);
  const empty = unkept(lines);
  const remarks = new Map([...[...empty].map((id): [string, string] => [id, T.type.headingEmpty]), ...draft.filter((f) => f.kind === "sides" && doubled(f.parts ?? [], kinds).size).map((f): [string, string] => [f.id, T.sides.doubled]), ...draft.filter((f) => missing(f, kinds)).map((f): [string, string] => [f.id, T.sides.missing])]);
  const family = [info.id];
  // Bounded: an import could make types each other's parent.
  for (let up = info.parent_type_id; up && !family.includes(up); up = types.find((t) => t.type_id === up)?.parent_type_id ?? null) family.push(up);
  const heading = lines.find((l): l is HeadingLine => l.id === selected && isHeading(l));
  const takenKeys = (except?: string) =>
    new Set([...info.inherited.map((i) => i.field.key), ...draft.filter((f) => f.id !== except).map((f) => f.key)]);

  const update = (patch: Partial<FieldDef> | Partial<HeadingLine>) => {
    setError(null);
    setLines((all) => all.map((l) => (l.id === selected ? ({ ...l, ...patch } as Line) : l)));
  };
  /** The same fields with something in them changed. */
  const put = (next: FieldDef[]) => {
    latest.current = next;
    setLines((all) => all.map((l) => next.find((f) => f.id === l.id) ?? l));
  };
  /** Another key: at once in the list, then, from the core, in the calculations that use it. Refused, it goes back. */
  const rekey = (id: string, key: string) => {
    const old = draft.find((f) => f.id === id)?.key;
    if (old === undefined || old === key) return;
    setError(null);
    put(draft.map((f) => (f.id === id ? { ...f, key } : f)));
    const run = async () => {
      const before = latest.current.map((f) => (f.id === id ? { ...f, key: old } : f));
      const still = () => latest.current.find((f) => f.id === id)?.key === key; // not discarded meanwhile
      try {
        const after = await withNewKey(info.id, before, id, key);
        const calculation = (f: FieldDef) => after.find((a) => a.id === f.id)?.calculation;
        const same = (f: FieldDef) => f.calculation && f.calculation === before.find((b) => b.id === f.id)?.calculation;
        if (still()) put(latest.current.map((f) => (same(f) ? { ...f, calculation: calculation(f) } : f)));
        return true;
      } catch (err) {
        if (still()) {
          put(latest.current.map((f) => (f.id === id ? { ...f, key: old } : f)));
          fail(err);
        }
        return false;
      }
    };
    const mine = (keyed.current ?? Promise.resolve()).then(run).finally(() => {
      if (keyed.current === mine) keyed.current = null;
    });
    keyed.current = mine;
  };
  const add = (kind: FieldKind = "text") => {
    const f = { ...newField(takenKeys()), kind };
    setLines((all) => [...all, f]);
    setSelected(f.id);
  };
  const addHeading = () => {
    const h = newHeading(unique(T.type.newHeading, new Set(lines.filter(isHeading).map((l) => l.heading))));
    setLines((all) => [...all, h]);
    setSelected(h.id);
  };
  const remove = (id: string) => {
    setLines((all) => all.filter((l) => l.id !== id));
    if (id === selected) setSelected(null);
    addRef.current?.focus();
  };
  const isWritten = (f: FieldDef) => writing[f.id] ?? (!!f.calculation?.expression && !chosenOf(f.calculation));
  const wrong = !!tried?.mistakes.length;
  const review_ = async () => {
    setError(null);
    // The click that asks for it also leaves the key box.
    if (keyed.current && !(await keyed.current)) return;
    const asked = latest.current;
    previewTypeChange(info.id, asked, info.schema_version)
      .then((ops) => {
        const of = JSON.stringify(asked);
        if (JSON.stringify(latest.current) === of) setReview({ of, ops });
      })
      .catch(fail);
  };
  const apply = () => {
    // The question goes at once, so it can't be answered twice.
    setReview(null);
    applyTypeChange(info.id, draft, info.schema_version)
      .then((t) => {
        keep.fields = undefined;
        load(t);
        onChanged(t, info.fields);
      })
      .catch(fail);
  };
  const rename = () => {
    if (name.trim() === info.name) return;
    renameType(info.id, name)
      .then(() => getType(info.id))
      .then((t) => {
        setInfo(t);
        onChanged(t);
      })
      .catch(fail);
  };
  // Re-parenting is saved at once but keeps any unsaved field edits.
  const reparent = (parent: string) =>
    setTypeParent(info.id, parent || null)
      .then(() => getType(info.id))
      .then((t) => {
        setInfo(t);
        onChanged(t);
      })
      .catch(fail);

  if (menu)
    menu.current = (id) => {
      const icon = { size: 15, "aria-hidden": true } as const;
      const from = info.inherited.find((i) => i.field.id === id || GROUP + i.field.group === id);
      const adding: MenuItem[] = [
        { label: T.type.addField, icon: <Plus {...icon} />, run: () => add() },
        { label: T.type.addCalculated, icon: <Calculator {...icon} />, run: () => add("calculated") },
        { label: T.type.addHeading, icon: <Heading {...icon} />, run: addHeading },
      ];
      if (from) return [[{ label: T.type.openType(from.from_type_name), icon: <Pencil {...icon} />, run: () => onEditType?.(from.from_type_id, from.from_type_name, from.field.id) }], adding];
      const i = lines.findIndex((l) => l.id === id);
      const f = lines[i];
      if (!f) return [adding];
      const as = (written: boolean) => () => {
        setSelected(id);
        setWriting((w) => ({ ...w, [id]: written }));
      };
      const move = (by: number) => () => setLines(moved(lines, i, by));
      return [
        [
          { label: isHeading(f) ? T.type.editHeading : T.type.editField, icon: <Pencil {...icon} />, run: () => setSelected(id) },
          { label: T.type.up, icon: <ArrowUp {...icon} />, disabled: i === 0, run: move(-1) },
          { label: T.type.down, icon: <ArrowDown {...icon} />, disabled: i === lines.length - 1, run: move(1) },
          { label: isHeading(f) ? T.type.removeHeading : T.type.removeField, icon: <Trash2 {...icon} />, run: () => remove(id) },
        ],
        isHeading(f) || f.kind !== "calculated"
          ? []
          : [
              { label: T.calc.chooseThis, icon: <ListChecks {...icon} />, run: as(false) },
              { label: T.calc.write, icon: <SquareFunction {...icon} />, run: as(true) },
              { label: T.calc.copy, icon: <Copy {...icon} />, disabled: !f.calculation?.expression, run: () => void navigator.clipboard.writeText(f.calculation!.expression).catch(fail) },
            ],
        adding,
        [
          { label: T.type.reviewApply, icon: <Check {...icon} />, disabled: !dirty || wrong, run: review_ },
          { label: T.type.discard, icon: <RotateCcw {...icon} />, disabled: !dirty, run: discard },
        ],
      ];
    };
  const discard = () => {
    keep.fields = undefined;
    load(info);
  };
  /** What the preview shows for a field: worked out from the unsaved calculations, if that is known. */
  const previewed = (f: FieldDef) => {
    const value = sample?.values[saved.get(f.id)?.key ?? f.key];
    const nothing = <span className="calc-missing">{T.common.none}</span>;
    if (f.kind === "relationships") return taken(f.from, related ?? [], kinds).length ? <RelationshipRow f={f} lines={related!} how={{ kinds, canon: true }} /> : nothing;
    if (f.kind !== "calculated")
      return value == null || value === "" || (Array.isArray(value) && !value.length) ? nothing : <FieldValue f={f} value={value} ed={{ timeline, linked: (id) => linkedIn(sample!.entry, id) }} links={sample!.entry.links} />;
    const now = tried?.examples.find((e) => e.id === sample?.entry.id)?.calculated.find((c) => c.key === f.key);
    const c = now ?? (f.id === selected && wrong ? undefined : sample?.entry.calculated.find((c) => c.key === (saved.get(f.id)?.key ?? f.key)));
    return c?.shown || (c?.needs.length ? <span className="calc-missing">{T.calc.needs(c.needs)}</span> : nothing);
  };
  const locked = (name: string) => info.inherited.filter((i) => (i.field.group ?? "") === name);
  const everything = [...info.inherited.map((i) => i.field), ...draft];
  const rowsShown: Group[] = grouped(everything.filter((f) => f.kind !== "sides")).map((g) => ({
    name: g.name,
    rows: g.fields.map((f) => (
      <div key={f.id} className={[f.kind === "rich_text" && "wide", f.id === selected && f.kind === "calculated" && "calc-now"].filter(Boolean).join(" ") || undefined}>
        <dt>{f.label}</dt>
        <dd>{previewed(f)}</dd>
      </div>
    )),
  }));
  const preview = [
    ...rowsShown,
    ...everything
      .filter((f) => f.kind === "sides")
      .map((f): Group => {
        const value = sample?.values[saved.get(f.id)?.key ?? f.key];
        const block = hasSides(f, value, related ?? [], kinds) ? <Sides f={f} value={value} lines={related ?? []} how={{ kinds, canon: true }} /> : <p className="muted">{T.sides.tip}</p>;
        return { name: f.label, rows: [], block };
      }),
  ];

  return (
    <div className="type-editor">
      <div className="type-head">
        <input aria-label={T.type.typeName} data-needed className="type-name" value={name} onChange={(e) => setName(e.target.value)} onBlur={rename} />
        <label className="inline">
          {T.type.inheritsFrom}
          <select
            aria-label={T.type.inheritsFrom}
            value={info.parent_type_id ?? ""}
            onChange={(e) => reparent(e.target.value)}
            title={info.entry_count > 0 ? T.type.parentLocked : undefined}
          >
            <option value="">{T.type.nothing}</option>
            {types
              .filter((t) => t.type_id !== info.id)
              .map((t) => (
                <option key={t.type_id} value={t.type_id}>
                  {t.name}
                </option>
              ))}
          </select>
        </label>
        <span className="muted">
          {T.common.count(info.entry_count)}
        </span>
        <span className="spacer" />
        <button type="button" className="ghost" onClick={() => deleteType(info.id).then(onDeleted).catch(fail)}>
          <Trash2 size={15} aria-hidden="true" /> {T.type.deleteType}
        </button>
      </div>
      {error && <p ref={banner} role="alert" tabIndex={-1} className="banner">{error}</p>}

      <div className="type-cols">
        <div className="type-fields">
          <ul className="tree" aria-label={T.type.fields}>
            {info.inherited.length > 0 && <li className="side-heading">{T.type.fromType(info.inherited[info.inherited.length - 1].from_type_name)}</li>}
            {grouped(info.inherited.map((i) => i.field)).map(({ name }) => (
              <Fragment key={name}>
                {name && (
                  <li className="locked heading" title={T.type.inheritedFrom(locked(name)[0].from_type_name)} data-picture={FIELD + GROUP + name} data-name={name} data-bare>
                    {name}
                  </li>
                )}
                {locked(name).map((i) => (
                  <li key={i.field.id} className="locked" title={T.type.inheritedFrom(i.from_type_name)} data-picture={FIELD + i.field.id} data-name={i.field.label} data-bare>
                    <Lock size={13} aria-hidden="true" /> {i.field.label} {i.field.kind === "calculated" && <CalcMark />}
                  </li>
                ))}
              </Fragment>
            ))}
            <li className="side-heading">{T.type.own}</li>
            {lines.length === 0 && <li className="side-empty">{T.type.noFields}</li>}
            <FieldRows menu fields={lines} remarks={remarks} selected={selected} onSelect={setSelected} onChange={setLines} />
          </ul>
          <button type="button" ref={addRef} className="ghost add" onClick={() => add()}>
            <Plus size={14} aria-hidden="true" /> {T.type.addField}
          </button>
          <button type="button" className="ghost add" onClick={addHeading}>
            <Heading size={14} aria-hidden="true" /> {T.type.addHeading}
          </button>
        </div>

        <div className="type-inspector form">
          {heading ? (
            <>
              <label>
                {T.type.heading}
                {/* Picked out, ready to type over. */}
                <input key={heading.id} autoFocus={heading.heading.startsWith(T.type.newHeading)} onFocus={(e) => e.target.value.startsWith(T.type.newHeading) && e.target.select()} value={heading.heading} onChange={(e) => update({ heading: e.target.value })} />
              </label>
              {empty.has(heading.id) && <p className="muted">{T.type.headingEmpty}</p>}
              <p className="muted">{T.type.headingHow}</p>
              <button type="button" className="ghost danger" title={T.type.removeHeadingHow} onClick={() => remove(heading.id)}>
                <Trash2 size={14} aria-hidden="true" /> {T.type.removeHeading}
              </button>
            </>
          ) : <FieldSettings
            handKeys={keep.handKeys}
            field={field}
            saved={field ? saved.get(field.id) : undefined}
            taken={takenKeys(field?.id)}
            types={types}
            onChange={update}
            onKey={(key) => rekey(selected!, key)}
            keyUsed={!!field && draft.some((f) => JSON.stringify(f.calculation ?? "").includes(field.key))}
            onRemove={() => remove(selected!)}
            sidesTaken={everything.some((f) => f.kind === "sides" && f.id !== field?.id)}
            own={field && (
              field.kind === "relationships" ? (
                <KindSettings field={field} kinds={kinds} family={family} onChange={update} />
              ) : field.kind === "sides" ? (
                <SidesSettings key={field.id} field={field} kinds={kinds} family={family} onChange={update} />
              ) : field.kind === "calculated" && (
                <CalculationSettings
                  key={field.id}
                  field={field}
                  tried={tried}
                  writing={isWritten(field)}
                  onWriting={(on) => setWriting((w) => ({ ...w, [field.id]: on }))}
                  onChange={(calculation: Calculation) => update({ calculation })}
                  at={at}
                  onPick={setPicked}
                />
              )
            )}
          />}
        </div>

        <aside className="type-preview" aria-label={T.type.preview}>
          <div className="side-heading">{sample ? T.type.previewOf(named(sample.entry.name)) : T.type.preview}</div>
          <FactBox
            key={sample?.entry.id}
            entry={sample?.entry ?? { id: info.id, name: info.name, type_name: "" }}
            head={!!sample}
            all
            list={sample?.entry.attachments ?? []}
            groups={preview}
            caption={(instead) => (sample?.entry.box_caption ? <FieldValue f={{ ...newField(new Set()), kind: "rich_text" }} value={sample.entry.box_caption} ed={{ timeline, linked: () => undefined }} links={sample.entry.links} /> : instead)}
          />
        </aside>
      </div>

      <div className="type-actions">
        <button type="button" className="ghost" aria-disabled={!dirty} onClick={() => dirty && discard()}>
          {T.type.discard}
        </button>
        <button type="button" className="primary" aria-disabled={!dirty || wrong} onClick={() => dirty && !wrong && review_()}>
          {T.type.reviewApply}
        </button>
      </div>

      {/* Not once something else is on the page than what is asked about. */}
      {review?.of === JSON.stringify(draft) && (
        <Review ops={review.ops} affected={T.type.affected} note={T.type.backupFirst} onBack={() => setReview(null)} onApply={apply} />
      )}
    </div>
  );
}

export const newField = (taken: Set<string>): FieldDef => ({
  id: crypto.randomUUID(),
  key: unique("new_field", taken),
  label: T.type.newField,
  kind: "text",
  required: false,
  indexed: false,
  min: null,
  max: null,
  pattern: null,
  options: [],
  target_type: null,
});

/** Whether these are the type's fields as they are saved. */
const isSame = (draft: FieldDef[], info: TypeInfo) => JSON.stringify(draft) === JSON.stringify(fieldsOf(linesOf(info.fields)));

const moved = <L,>(fields: L[], i: number, by: number) => {
  const next = [...fields];
  [next[i], next[i + by]] = [next[i + by], next[i]];
  return next;
};

const CalcMark = () => <Calculator size={13} className="calc-mark" role="img" aria-label={T.calc.mark} />;

/** The lines of a field list, each with its buttons to move it. `menu`: a right-click gives its own list; `remarks`: what is wrong with one, by its id. */
export function FieldRows<L extends Line>({ fields, remarks, selected, menu, onSelect, onChange }: { fields: L[]; remarks?: Map<string, string>; selected: string | null; menu?: boolean; onSelect: (id: string) => void; onChange: (fields: L[]) => void }) {
  const move = (i: number, by: number) => onChange(moved(fields, i, by));
  return (
    <>
      {fields.map((f, i) => {
        const label = isHeading(f) ? named(f.heading) : f.label;
        return (
        <li key={f.id} className={`field-row${isHeading(f) ? " heading" : ""}`} {...(menu ? { "data-picture": FIELD + f.id, "data-name": label, "data-bare": true } : {})}>
          <button type="button" aria-current={selected === f.id || undefined} className={`tree-item${selected === f.id ? " selected" : ""}`} onClick={() => onSelect(f.id)}>
            <span className="grow">
              {label}
              {remarks?.has(f.id) && <small>{remarks.get(f.id)}</small>}
            </span>
            {!isHeading(f) && f.kind === "calculated" && <> <CalcMark /></>}
          </button>
          <button type="button" className="ghost icon" aria-label={T.type.moveUp(label)} aria-disabled={i === 0} onClick={() => i > 0 && move(i, -1)}>
            <ArrowUp size={13} aria-hidden="true" />
          </button>
          <button type="button" className="ghost icon" aria-label={T.type.moveDown(label)} aria-disabled={i === fields.length - 1} onClick={() => i < fields.length - 1 && move(i, 1)}>
            <ArrowDown size={13} aria-hidden="true" />
          </button>
        </li>
        );
      })}
    </>
  );
}

function KeyBox({ value, onChange, onLeave }: { value: string; onChange: (key: string) => void; onLeave?: (key: string) => void }) {
  const [typed, setTyped] = useState<string | null>(null);
  return (
    <input
      value={typed ?? value}
      onChange={(e) => {
        if (onLeave) setTyped(e.target.value);
        onChange(e.target.value);
      }}
      onBlur={() => {
        if (typed !== null) onLeave?.(typed.trim());
        setTyped(null);
      }}
    />
  );
}

/** What a kind of relationship can't have as a field of its own. */
const OF_ENTRIES = ["calculated", "reference", "reference_list", "relationships", "sides"];

/** One field's settings, of a type or, with `relationship`, of a kind of relationship (nothing in OF_ENTRIES, no index). */
export function FieldSettings({
  field,
  saved,
  taken,
  types = [],
  relationship,
  handKeys,
  own,
  sidesTaken,
  onChange: update,
  onKey,
  keyUsed,
  onRemove,
}: {
  field: FieldDef | null;
  saved: FieldDef | undefined;
  taken: Set<string>;
  types?: Category[];
  relationship?: boolean;
  /** New fields whose key was typed by hand: their key no longer follows the label. */
  handKeys: Set<string>;
  /** What only this sort of field has: how it is worked out, or what it takes from relationships. */
  own?: ReactNode;
  /** The type has its one field of sides already. */
  sidesTaken?: boolean;
  onChange: (patch: Partial<FieldDef>) => void;
  /** Takes a typed key once its box is left. Without it every letter counts at once. */
  onKey?: (key: string) => void;
  /** A calculation names it, so a new field's key stays when its label changes. */
  keyUsed?: boolean;
  onRemove: () => void;
}) {
  if (!field) return <p className="muted">{T.type.select}</p>;
  const limits = T.type.limits[field.kind];
  const savedOptions = new Set(saved?.options.map((o) => o.key) ?? []);
  return (
    <>
      <div className="pair">
        <label>
          {T.type.label}
          <input
            data-needed
            value={field.label}
            onChange={(e) => {
              const label = e.target.value;
              // A new field's key follows its label; an existing key changes only on purpose (a migration).
              const follow = !saved && !handKeys.has(field.id) && !keyUsed;
              update(follow ? { label, key: unique(keyFrom(label) || "field", taken) } : { label });
            }}
          />
        </label>
        <label>
          {T.type.key}
          <KeyBox
            key={field.id}
            value={field.key}
            onChange={(key) => {
              handKeys.add(field.id);
              if (!onKey) update({ key });
            }}
            onLeave={onKey}
          />
        </label>
      </div>
      <label>
        {T.type.kind}
        <select value={field.kind} onChange={(e) => {
          const kind = e.target.value as FieldKind;
          // A field of sides is mostly called just that, and has a line to begin with.
          if (kind !== "sides") return update({ kind });
          const named = saved || field.label !== T.type.newField ? {} : { label: T.sides.sides, ...(!handKeys.has(field.id) && !keyUsed && { key: unique(keyFrom(T.sides.sides), taken) }) };
          update({ kind, ...named, parts: field.parts?.length ? field.parts : [newPart()] });
        }}>
          {Object.entries(T.type.kinds)
            .filter(([k]) => k === field.kind || !(relationship ? OF_ENTRIES.includes(k) : k === "sides" && sidesTaken))
            .map(([k, l]) => (
              <option key={k} value={k}>
                {l}
              </option>
            ))}
        </select>
      </label>
      {own}
      {limits && (
        <div className="pair">
          {limits.map(
            (l, i) =>
              l && (
                <label key={l}>
                  {l}
                  <input
                    type="number"
                    value={(i === 0 ? field.min : field.max) ?? ""}
                    onChange={(e) => update({ [i === 0 ? "min" : "max"]: e.target.value === "" ? null : Number(e.target.value) })}
                  />
                </label>
              ),
          )}
        </div>
      )}
      {field.kind === "text" && (
        <label>
          {T.type.pattern}
          <input value={field.pattern ?? ""} placeholder={T.type.patternExample} onChange={(e) => update({ pattern: e.target.value || null })} />
        </label>
      )}
      {(field.kind === "reference" || field.kind === "reference_list") && (
        <label>
          {T.type.linksTo}
          <select value={field.target_type ?? ""} onChange={(e) => update({ target_type: e.target.value || null })}>
            <option value="">{T.type.anyEntry}</option>
            {types.map((t) => (
              <option key={t.type_id} value={t.type_id}>
                {t.name}
              </option>
            ))}
          </select>
        </label>
      )}
      {field.kind === "enum" && (
        <fieldset className="options">
          <legend>{T.type.options}</legend>
          {field.options.map((o, i) => (
            <div key={i} className="option-row">
              <input
                aria-label={T.type.optionLabel(i + 1)}
                value={o.label}
                onChange={(e) => {
                  const label = e.target.value;
                  const others = new Set(field.options.filter((_, j) => j !== i).map((x) => x.key));
                  const options = field.options.map((x, j) => (j === i ? { label, key: savedOptions.has(x.key) ? x.key : unique(keyFrom(label) || "option", others) } : x));
                  update({ options });
                }}
              />
              <button type="button" className="ghost icon" aria-label={T.type.optionRemove(i + 1)} onClick={() => update({ options: field.options.filter((_, j) => j !== i) })}>
                <Trash2 size={13} aria-hidden="true" />
              </button>
            </div>
          ))}
          <button type="button" className="ghost" onClick={() => update({ options: [...field.options, { key: unique("option", new Set(field.options.map((o) => o.key))), label: "" }] })}>
            <Plus size={13} aria-hidden="true" /> {T.type.addOption}
          </button>
        </fieldset>
      )}
      {!["calculated", "relationships", "sides"].includes(field.kind) && (
        <div className="checks">
          <label className="check">
            <input type="checkbox" checked={field.required} onChange={(e) => update({ required: e.target.checked })} /> {T.type.required}
          </label>
          {!relationship && (
            <label className="check" title={T.type.searchableHow}>
              <input type="checkbox" checked={field.indexed} onChange={(e) => update({ indexed: e.target.checked })} /> {T.type.searchable}
            </label>
          )}
        </div>
      )}
      <button type="button" className="ghost danger" onClick={onRemove}>
        <Trash2 size={14} aria-hidden="true" /> {T.type.removeField}
      </button>
    </>
  );
}

/**
 * A refusal stands above the form, out of sight of the button that was pressed: brings it into view, with the focus
 * on the first box it is about, or on itself.
 */
export function useShownError(error: string | null, banner: { current: HTMLElement | null }) {
  useEffect(() => {
    const shown = banner.current;
    if (!shown) return;
    const form = shown.parentElement!;
    // The boxes a kind or a field can't do without, in the order they stand.
    const empty = [...form.querySelectorAll<HTMLInputElement>("input[data-needed]")].find((i) => !i.value.trim());
    empty?.closest("details")?.setAttribute("open", "");
    shown.scrollIntoView?.({ block: "nearest" });
    (empty ?? shown).focus({ preventScroll: true });
  }, [error]);
}

/** What applying would do, asked before it is done. It takes the focus; Esc or Back gives it back. */
export function Review({ ops, affected, note, none, onBack, onApply }: { ops: ChangeOp[]; affected: (n: number) => string; note?: string; none?: string; onBack: () => void; onApply: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    const box = ref.current!;
    box.scrollIntoView?.({ block: "nearest" });
    box.focus({ preventScroll: true });
    // Closed by typing elsewhere, it leaves the focus there.
    return () => {
      if (document.activeElement === document.body || box.contains(document.activeElement)) before?.focus();
    };
  }, []);
  return (
    <div role="dialog" aria-label={T.type.review} className="review" ref={ref} tabIndex={-1} onKeyDown={(e) => e.key === "Escape" && onBack()}>
      <p className="empty-title">{ops.length || !none ? T.type.willApply : none}</p>
      <ul>
        {ops.map((op, i) => (
          <li key={i}>
            {op.description}
            {op.entries_affected > 0 && <span className="muted">{affected(op.entries_affected)}</span>}
          </li>
        ))}
      </ul>
      {note && <p className="muted">{note}</p>}
      <div className="type-actions">
        <button type="button" className="ghost" onClick={onBack}>
          {T.type.back}
        </button>
        <button type="button" className="primary" onClick={onApply}>
          {T.type.apply}
        </button>
      </div>
    </div>
  );
}
