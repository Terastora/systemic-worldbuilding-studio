import { ArrowDown, ArrowUp, Calculator, Check, Copy, ListChecks, Lock, Pencil, Plus, RotateCcw, SquareFunction, Trash2 } from "lucide-react";
import { type ReactNode, type RefObject, useEffect, useRef, useState } from "react";
import {
  applyTypeChange,
  type Category,
  type ChangeOp,
  deleteType,
  errorMessage,
  type FieldDef,
  type FieldKind,
  getEntry,
  getType,
  listEntries,
  listLinkTargets,
  previewTypeChange,
  renameType,
  setTypeParent,
  type TypeInfo,
  withNewKey,
  type RelationshipType,
} from "./api";
import type { Calculated } from "./bindings/Calculated";
import type { Calculation } from "./bindings/Calculation";
import type { WordsByField } from "./bindings/WordsByField";
import { CalculationSettings, useTried } from "./Calculation";
import type { MenuItem } from "./pictures";
import { chosenOf } from "./recipes";
import { named, show as showValue } from "./shown";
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

const isLink = (f: FieldDef) => f.kind === "reference" || f.kind === "reference_list";

function show(v: unknown): string {
  if (v === undefined || v === null || v === "") return T.common.none;
  if (typeof v === "boolean") return v ? T.common.yes : T.common.no;
  if (Array.isArray(v)) return v.map(show).join(", ");
  return showValue(v);
}

/** What a page's editor holds unsaved. The workspace keeps one for each open page, so leaving it loses nothing. */
export type Keep = {
  kind?: RelationshipType;
  fields?: FieldDef[];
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

type Props = {
  keep?: Keep;
  menu?: RefObject<FieldMenu | null>;
  /** Opens the editor of another type, at one of its fields. */
  onEditType?: (typeId: string, name: string, field: string) => void;
  typeId: string;
  timeline: string;
  types: Category[];
  onChanged: (info: TypeInfo) => void;
  onDeleted: () => void;
};

/** Direction C: field list, the selected field's settings, and a live infobox preview. */
export default function TypeEditor({ typeId, timeline, types, onChanged, onDeleted, keep: kept, menu, onEditType }: Props) {
  const [keep] = useState(() => kept ?? newKeep());
  const [info, setInfo] = useState<TypeInfo | null>(null);
  const [draft, setDraft] = useState<FieldDef[]>([]);
  const [name, setName] = useState("");
  const [selected, setSelected] = useState<string | null>(keep.selected ?? null);
  keep.selected = selected;
  const [review, setReview] = useState<{ of: FieldDef[]; ops: ChangeOp[] } | null>(null);
  const [firstId, setFirstId] = useState<string>();
  const [picked, setPicked] = useState<string>();
  const [sample, setSample] = useState<{ id: string; name: string; values: Record<string, unknown>; calculated: Calculated[]; names: Map<string, string> | null } | null>(null);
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
    setDraft(keep.fields && keep.version === t.schema_version ? keep.fields : t.fields);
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
  const linking = [...(info?.inherited.map((i) => i.field) ?? []), ...draft].some(isLink);
  useEffect(() => {
    if (!at) return;
    let live = true;
    const names = linking ? listLinkTargets(timeline, null).then((all) => new Map(all.map((t) => [t.id, t.name]))).catch(() => null) : null;
    Promise.all([getEntry(timeline, at), names])
      .then(([e, names]) => live && e && setSample({ id: e.id, name: e.name, values: JSON.parse(e.attributes), calculated: e.calculated, names }))
      .catch(() => {}); // a damaged sample just leaves the preview empty
    return () => {
      live = false;
    };
  }, [at, timeline, version, linking]);

  useEffect(() => {
    if (!info) return;
    keep.fields = JSON.stringify(draft) === JSON.stringify(info.fields) ? undefined : draft;
    keep.version = info.schema_version;
  }, [info, draft]);

  if (!info) return error ? <p role="alert" className="banner">{error}</p> : null;

  const saved = new Map(info.fields.map((f) => [f.id, f]));
  const dirty = JSON.stringify(draft) !== JSON.stringify(info.fields);
  const takenKeys = (except?: string) =>
    new Set([...info.inherited.map((i) => i.field.key), ...draft.filter((f) => f.id !== except).map((f) => f.key)]);

  const update = (patch: Partial<FieldDef>) => {
    setError(null);
    setDraft((d) => d.map((f) => (f.id === selected ? { ...f, ...patch } : f)));
  };
  const put = (next: FieldDef[]) => {
    latest.current = next;
    setDraft(next);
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
    setDraft((d) => [...d, f]);
    setSelected(f.id);
  };
  const remove = (id: string) => {
    setDraft((d) => d.filter((f) => f.id !== id));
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
      .then((ops) => latest.current === asked && setReview({ of: asked, ops }))
      .catch(fail);
  };
  const apply = () => {
    // The question goes at once, so it can't be answered twice.
    setReview(null);
    applyTypeChange(info.id, draft, info.schema_version)
      .then((t) => {
        keep.fields = undefined;
        load(t);
        onChanged(t);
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
      const from = info.inherited.find((i) => i.field.id === id);
      const adding: MenuItem[] = [
        { label: T.type.addField, icon: <Plus {...icon} />, run: () => add() },
        { label: T.type.addCalculated, icon: <Calculator {...icon} />, run: () => add("calculated") },
      ];
      if (from) return [[{ label: T.type.openType(from.from_type_name), icon: <Pencil {...icon} />, run: () => onEditType?.(from.from_type_id, from.from_type_name, id) }], adding];
      const i = draft.findIndex((f) => f.id === id);
      const f = draft[i];
      if (!f) return [adding];
      const as = (written: boolean) => () => {
        setSelected(id);
        setWriting((w) => ({ ...w, [id]: written }));
      };
      const move = (by: number) => () => setDraft(moved(draft, i, by));
      return [
        [
          { label: T.type.editField, icon: <Pencil {...icon} />, run: () => setSelected(id) },
          { label: T.type.up, icon: <ArrowUp {...icon} />, disabled: i === 0, run: move(-1) },
          { label: T.type.down, icon: <ArrowDown {...icon} />, disabled: i === draft.length - 1, run: move(1) },
          { label: T.type.removeField, icon: <Trash2 {...icon} />, run: () => remove(id) },
        ],
        f.kind !== "calculated"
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
    if (isLink(f)) {
      const ids = [value ?? []].flat().filter((id): id is string => typeof id === "string" && id !== "");
      return show(sample?.names ? ids.map((id) => named(sample.names!.get(id) ?? T.type.goneEntry)).join(", ") : undefined);
    }
    if (f.kind !== "calculated") return show(value);
    const now = tried?.examples.find((e) => e.id === sample?.id)?.calculated.find((c) => c.key === f.key);
    const c = now ?? (f.id === selected && wrong ? undefined : sample?.calculated.find((c) => c.key === (saved.get(f.id)?.key ?? f.key)));
    return c?.shown || (c?.needs.length ? <span className="calc-missing">{T.calc.needs(c.needs)}</span> : show(undefined));
  };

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
            {info.inherited.map((i) => (
              <li key={i.field.id} className="locked" title={T.type.inheritedFrom(i.from_type_name)} data-picture={FIELD + i.field.id} data-name={i.field.label} data-bare>
                <Lock size={13} aria-hidden="true" /> {i.field.label} {i.field.kind === "calculated" && <CalcMark />}
              </li>
            ))}
            <li className="side-heading">{T.type.own}</li>
            {draft.length === 0 && <li className="side-empty">{T.type.noFields}</li>}
            <FieldRows menu fields={draft} selected={selected} onSelect={setSelected} onChange={setDraft} />
          </ul>
          <button type="button" ref={addRef} className="ghost add" onClick={() => add()}>
            <Plus size={14} aria-hidden="true" /> {T.type.addField}
          </button>
        </div>

        <div className="type-inspector form">
          <FieldSettings
            handKeys={keep.handKeys}
            field={field}
            saved={field ? saved.get(field.id) : undefined}
            taken={takenKeys(field?.id)}
            types={types}
            onChange={update}
            onKey={(key) => rekey(selected!, key)}
            keyUsed={!!field && draft.some((f) => JSON.stringify(f.calculation ?? "").includes(field.key))}
            onRemove={() => remove(selected!)}
            calculation={
              field?.kind === "calculated" && (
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
            }
          />
        </div>

        <aside className="type-preview" aria-label={T.type.preview}>
          <div className="side-heading">{sample ? T.type.previewOf(named(sample.name)) : T.type.preview}</div>
          <dl className="infobox">
            {[...info.inherited.map((i) => i.field), ...draft].map((f) => (
              <div key={f.id} className={f.id === selected && f.kind === "calculated" ? "calc-now" : undefined}>
                <dt>{f.label}</dt>
                <dd>{previewed(f)}</dd>
              </div>
            ))}
          </dl>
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
      {review?.of === draft && (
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

const moved = (fields: FieldDef[], i: number, by: number) => {
  const next = [...fields];
  [next[i], next[i + by]] = [next[i + by], next[i]];
  return next;
};

const CalcMark = () => <Calculator size={13} className="calc-mark" role="img" aria-label={T.calc.mark} />;

/** The lines of a field list, each with its buttons to move it. `menu`: a right-click gives its own list. */
export function FieldRows({ fields, selected, menu, onSelect, onChange }: { fields: FieldDef[]; selected: string | null; menu?: boolean; onSelect: (id: string) => void; onChange: (fields: FieldDef[]) => void }) {
  const move = (i: number, by: number) => onChange(moved(fields, i, by));
  return (
    <>
      {fields.map((f, i) => (
        <li key={f.id} className="field-row" {...(menu ? { "data-picture": FIELD + f.id, "data-name": f.label, "data-bare": true } : {})}>
          <button type="button" aria-current={selected === f.id || undefined} className={`tree-item${selected === f.id ? " selected" : ""}`} onClick={() => onSelect(f.id)}>
            <span className="grow">{f.label}</span>
            {f.kind === "calculated" && <> <CalcMark /></>}
          </button>
          <button type="button" className="ghost icon" aria-label={T.type.moveUp(f.label)} aria-disabled={i === 0} onClick={() => i > 0 && move(i, -1)}>
            <ArrowUp size={13} aria-hidden="true" />
          </button>
          <button type="button" className="ghost icon" aria-label={T.type.moveDown(f.label)} aria-disabled={i === fields.length - 1} onClick={() => i < fields.length - 1 && move(i, 1)}>
            <ArrowDown size={13} aria-hidden="true" />
          </button>
        </li>
      ))}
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

/** One field's settings, of a type or, with `relationship`, of a kind of relationship (no links, no index). */
export function FieldSettings({
  field,
  saved,
  taken,
  types = [],
  relationship,
  handKeys,
  calculation,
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
  /** How it is worked out, if it is. */
  calculation?: ReactNode;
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
        <select value={field.kind} onChange={(e) => update({ kind: e.target.value as FieldKind })}>
          {Object.entries(T.type.kinds)
            .filter(([k]) => k === field.kind || !(relationship && (k === "calculated" || k.startsWith("reference"))))
            .map(([k, l]) => (
              <option key={k} value={k}>
                {l}
              </option>
            ))}
        </select>
      </label>
      {calculation}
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
      {field.kind !== "calculated" && (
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
