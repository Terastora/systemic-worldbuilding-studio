import { ArrowDown, ArrowUp, Lock, Plus, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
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
  previewTypeChange,
  renameType,
  setTypeParent,
  type TypeInfo,
  type RelationshipType,
} from "./api";
import type { WordsByField } from "./bindings/WordsByField";
import { show as showValue } from "./shown";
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
  /** A kind's typed words, by the field they depend on. */
  words: Record<string, WordsByField["words"]>;
};
export const newKeep = (): Keep => ({ handKeys: new Set(), words: {} });

type Props = {
  keep?: Keep;
  typeId: string;
  timeline: string;
  types: Category[];
  onChanged: (info: TypeInfo) => void;
  onDeleted: () => void;
};

/** Direction C: field list, the selected field's settings, and a live infobox preview. */
export default function TypeEditor({ typeId, timeline, types, onChanged, onDeleted, keep: kept }: Props) {
  const [keep] = useState(() => kept ?? newKeep());
  const [info, setInfo] = useState<TypeInfo | null>(null);
  const [draft, setDraft] = useState<FieldDef[]>([]);
  const [name, setName] = useState("");
  const [selected, setSelected] = useState<string | null>(null);
  const [review, setReview] = useState<ChangeOp[] | null>(null);
  const [sample, setSample] = useState<Record<string, unknown>>({});
  const [error, setError] = useState<string | null>(null);
  const banner = useRef<HTMLParagraphElement>(null);
  useShownError(error, banner);
  const fail = (err: unknown) => setError(errorMessage(err));
  const addRef = useRef<HTMLButtonElement>(null);
  // A preview that arrives after further typing is about something else.
  const latest = useRef(draft);
  latest.current = draft;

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
  useEffect(() => {
    listEntries(timeline, typeId)
      .then((list) => (list?.[0] ? getEntry(timeline, list[0].id) : null))
      .then((e) => {
        try {
          if (e) setSample({ ...JSON.parse(e.attributes), ...Object.fromEntries(e.calculated.map((c) => [c.key, c.shown])) });
        } catch {
          /* a damaged sample just leaves the preview empty */
        }
      })
      .catch(() => {});
  }, [typeId, timeline, version]);

  useEffect(() => {
    if (!info) return;
    keep.fields = JSON.stringify(draft) === JSON.stringify(info.fields) ? undefined : draft;
    keep.version = info.schema_version;
  }, [info, draft]);
  // What is being asked about is no longer what is on the page.
  useEffect(() => setReview(null), [draft]);

  if (!info) return error ? <p role="alert" className="banner">{error}</p> : null;

  const saved = new Map(info.fields.map((f) => [f.id, f]));
  const dirty = JSON.stringify(draft) !== JSON.stringify(info.fields);
  const field = draft.find((f) => f.id === selected) ?? null;
  const takenKeys = (except?: string) =>
    new Set([...info.inherited.map((i) => i.field.key), ...draft.filter((f) => f.id !== except).map((f) => f.key)]);

  const update = (patch: Partial<FieldDef>) => {
    setError(null);
    setDraft((d) => d.map((f) => (f.id === selected ? { ...f, ...patch } : f)));
  };
  const add = () => {
    const f = newField(takenKeys());
    setDraft((d) => [...d, f]);
    setSelected(f.id);
  };
  const review_ = () => {
    setError(null);
    previewTypeChange(info.id, draft, info.schema_version)
      .then((ops) => latest.current === draft && setReview(ops))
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
              <li key={i.field.id} className="locked" title={T.type.inheritedFrom(i.from_type_name)}>
                <Lock size={13} aria-hidden="true" /> {i.field.label}
              </li>
            ))}
            <li className="side-heading">{T.type.own}</li>
            {draft.length === 0 && <li className="side-empty">{T.type.noFields}</li>}
            <FieldRows fields={draft} selected={selected} onSelect={setSelected} onChange={setDraft} />
          </ul>
          <button type="button" ref={addRef} className="ghost add" onClick={add}>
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
            onRemove={() => {
              setDraft((d) => d.filter((f) => f.id !== selected));
              setSelected(null);
              addRef.current?.focus();
            }}
          />
        </div>

        <aside className="type-preview" aria-label={T.type.preview}>
          <div className="side-heading">{T.type.preview}</div>
          <dl className="infobox">
            {[...info.inherited.map((i) => i.field), ...draft].map((f) => (
              <div key={f.id}>
                <dt>{f.label}</dt>
                <dd>{show(sample[saved.get(f.id)?.key ?? f.key])}</dd>
              </div>
            ))}
          </dl>
        </aside>
      </div>

      <div className="type-actions">
        <button type="button" className="ghost" aria-disabled={!dirty} onClick={() => dirty && ((keep.fields = undefined), load(info))}>
          {T.type.discard}
        </button>
        <button type="button" className="primary" aria-disabled={!dirty} onClick={() => dirty && review_()}>
          {T.type.reviewApply}
        </button>
      </div>

      {review && (
        <Review ops={review} affected={T.type.affected} note={T.type.backupFirst} onBack={() => setReview(null)} onApply={apply} />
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

/** The lines of a field list, each with its buttons to move it. */
export function FieldRows({ fields, selected, onSelect, onChange }: { fields: FieldDef[]; selected: string | null; onSelect: (id: string) => void; onChange: (fields: FieldDef[]) => void }) {
  const move = (i: number, by: number) => {
    const next = [...fields];
    [next[i], next[i + by]] = [next[i + by], next[i]];
    onChange(next);
  };
  return (
    <>
      {fields.map((f, i) => (
        <li key={f.id} className="field-row">
          <button type="button" aria-current={selected === f.id || undefined} className={`tree-item${selected === f.id ? " selected" : ""}`} onClick={() => onSelect(f.id)}>
            {f.label}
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

/** One field's settings, of a type or, with `relationship`, of a kind of relationship (no links, no index). */
export function FieldSettings({
  field,
  saved,
  taken,
  types = [],
  relationship,
  handKeys,
  onChange: update,
  onRemove,
}: {
  field: FieldDef | null;
  saved: FieldDef | undefined;
  taken: Set<string>;
  types?: Category[];
  relationship?: boolean;
  /** New fields whose key was typed by hand: their key no longer follows the label. */
  handKeys: Set<string>;
  onChange: (patch: Partial<FieldDef>) => void;
  onRemove: () => void;
}) {
  if (!field) return <p className="muted">{T.type.select}</p>;
  const limits = T.type.limits[field.kind];
  const savedOptions = new Set(saved?.options.map((o) => o.key) ?? []);
  return (
    <>
      <label>
        {T.type.label}
        <input
          data-needed
          value={field.label}
          onChange={(e) => {
            const label = e.target.value;
            // A new field's key follows its label; an existing key changes only on purpose (a migration).
            const follow = !saved && !handKeys.has(field.id);
            update(follow ? { label, key: unique(keyFrom(label) || "field", taken) } : { label });
          }}
        />
      </label>
      <label>
        {T.type.key}
        <input
          value={field.key}
          onChange={(e) => {
            handKeys.add(field.id);
            update({ key: e.target.value });
          }}
        />
      </label>
      <label>
        {T.type.kind}
        <select value={field.kind} onChange={(e) => update({ kind: e.target.value as FieldKind })}>
          {Object.entries(T.type.kinds)
            .filter(([k]) => k === field.kind || (![k, field.kind].includes("calculated") && !(relationship && k.startsWith("reference"))))
            .map(([k, l]) => (
              <option key={k} value={k}>
                {l}
              </option>
            ))}
        </select>
      </label>
      {field.kind === "calculated" && (
        <label>
          {T.type.calculation}
          <input readOnly value={field.calculation?.expression ?? ""} />
        </label>
      )}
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
