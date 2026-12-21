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
} from "./api";

const KINDS: [FieldKind, string][] = [
  ["text", "Text"],
  ["rich_text", "Rich text"],
  ["number", "Number"],
  ["boolean", "Yes / no"],
  ["date", "Date range"],
  ["enum", "Choice from a list"],
  ["reference", "Link to an entry"],
  ["reference_list", "Links to entries"],
];

/** Same shape the core accepts for keys: lowercase letters, digits and _, starting with a letter. */
export function keyFrom(label: string): string {
  let k = label
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "");
  if (!/^[a-z]/.test(k)) k = `f_${k}`.replace(/_+$/, "");
  return k.slice(0, 63);
}

const unique = (base: string, taken: Set<string>) => {
  let k = base;
  for (let n = 2; taken.has(k); n++) k = `${base}_${n}`;
  return k;
};

function show(v: unknown): string {
  if (v === undefined || v === null || v === "") return "—";
  if (typeof v === "boolean") return v ? "Yes" : "No";
  if (Array.isArray(v)) return v.map(show).join(", ");
  if (typeof v === "object") {
    const d = v as { from?: { entered?: string }; to?: { entered?: string } };
    if (d.from || d.to) return [d.from?.entered, d.to?.entered].filter(Boolean).join(" – ");
    return JSON.stringify(v);
  }
  return String(v);
}

type Props = {
  typeId: string;
  timeline: string;
  types: Category[];
  onChanged: (info: TypeInfo) => void;
  onDeleted: () => void;
};

/** Direction C: field list, the selected field's settings, and a live infobox preview. */
export default function TypeEditor({ typeId, timeline, types, onChanged, onDeleted }: Props) {
  const [info, setInfo] = useState<TypeInfo | null>(null);
  const [draft, setDraft] = useState<FieldDef[]>([]);
  const [name, setName] = useState("");
  const [selected, setSelected] = useState<string | null>(null);
  const [review, setReview] = useState<ChangeOp[] | null>(null);
  const [sample, setSample] = useState<Record<string, unknown>>({});
  const [error, setError] = useState<string | null>(null);
  // New fields whose key was typed by hand: their key no longer follows the label.
  const [handKeys, setHandKeys] = useState<Set<string>>(new Set());
  const fail = (err: unknown) => setError(errorMessage(err));
  const reviewRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (review) reviewRef.current?.scrollIntoView?.({ block: "nearest", behavior: "smooth" });
  }, [review]);

  const load = (t: TypeInfo) => {
    setInfo(t);
    setDraft(t.fields);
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
          if (e) setSample(JSON.parse(e.attributes));
        } catch {
          /* a damaged sample just leaves the preview empty */
        }
      })
      .catch(() => {});
  }, [typeId, timeline, version]);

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
    const f: FieldDef = {
      id: crypto.randomUUID(),
      key: unique("new_field", takenKeys()),
      label: "New field",
      kind: "text",
      required: false,
      indexed: false,
      min: null,
      max: null,
      pattern: null,
      options: [],
      target_type: null,
    };
    setDraft((d) => [...d, f]);
    setSelected(f.id);
  };
  const move = (i: number, by: number) =>
    setDraft((d) => {
      const next = [...d];
      [next[i], next[i + by]] = [next[i + by], next[i]];
      return next;
    });
  const review_ = () => {
    setError(null);
    previewTypeChange(info.id, draft, info.schema_version).then(setReview).catch(fail);
  };
  const apply = () =>
    applyTypeChange(info.id, draft, info.schema_version)
      .then((t) => {
        load(t);
        onChanged(t);
      })
      .catch(fail);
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

  const limits =
    field && { text: ["Min length", "Max length"], rich_text: [null, "Max length"], number: ["Min", "Max"], reference_list: ["Min entries", "Max entries"] }[
      field.kind as string
    ];
  const savedOptions = new Set((field && saved.get(field.id)?.options.map((o) => o.key)) ?? []);

  return (
    <div className="type-editor">
      <div className="type-head">
        <input aria-label="Type name" className="type-name" value={name} onChange={(e) => setName(e.target.value)} onBlur={rename} />
        <label className="inline">
          Inherits from
          <select
            aria-label="Inherits from"
            value={info.parent_type_id ?? ""}
            onChange={(e) => reparent(e.target.value)}
            title={info.entry_count > 0 ? "The parent can only change while the type has no entries" : undefined}
          >
            <option value="">Nothing</option>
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
          {info.entry_count} {info.entry_count === 1 ? "entry" : "entries"}
        </span>
        <span className="spacer" />
        <button type="button" className="ghost" onClick={() => deleteType(info.id).then(onDeleted).catch(fail)}>
          <Trash2 size={15} aria-hidden="true" /> Delete type
        </button>
      </div>
      {error && <p role="alert" className="banner">{error}</p>}

      <div className="type-cols">
        <div className="type-fields">
          <ul className="tree" aria-label="Fields">
            {info.inherited.length > 0 && <li className="side-heading">From {info.inherited[info.inherited.length - 1].from_type_name}</li>}
            {info.inherited.map((i) => (
              <li key={i.field.id} className="locked" title={`Inherited from ${i.from_type_name}`}>
                <Lock size={13} aria-hidden="true" /> {i.field.label}
              </li>
            ))}
            <li className="side-heading">Own fields</li>
            {draft.length === 0 && <li className="side-empty">No fields yet</li>}
            {draft.map((f, i) => (
              <li key={f.id} className="field-row">
                <button type="button" className={`tree-item${selected === f.id ? " selected" : ""}`} onClick={() => setSelected(f.id)}>
                  {f.label}
                </button>
                <button type="button" className="ghost icon" aria-label={`Move ${f.label} up`} aria-disabled={i === 0} onClick={() => i > 0 && move(i, -1)}>
                  <ArrowUp size={13} aria-hidden="true" />
                </button>
                <button
                  type="button"
                  className="ghost icon"
                  aria-label={`Move ${f.label} down`}
                  aria-disabled={i === draft.length - 1}
                  onClick={() => i < draft.length - 1 && move(i, 1)}
                >
                  <ArrowDown size={13} aria-hidden="true" />
                </button>
              </li>
            ))}
          </ul>
          <button type="button" className="ghost add" onClick={add}>
            <Plus size={14} aria-hidden="true" /> Add field
          </button>
        </div>

        <div className="type-inspector form">
          {!field ? (
            <p className="muted">Select a field to edit it, or add one.</p>
          ) : (
            <>
              <label>
                Label
                <input
                  value={field.label}
                  onChange={(e) => {
                    const label = e.target.value;
                    // A new field's key follows its label; an existing key changes only on purpose (a migration).
                    const follow = !saved.has(field.id) && !handKeys.has(field.id);
                    update(follow ? { label, key: unique(keyFrom(label) || "field", takenKeys(field.id)) } : { label });
                  }}
                />
              </label>
              <label>
                Key
                <input
                  value={field.key}
                  onChange={(e) => {
                    setHandKeys((h) => new Set(h).add(field.id));
                    update({ key: e.target.value });
                  }}
                />
              </label>
              <label>
                Field type
                <select value={field.kind} onChange={(e) => update({ kind: e.target.value as FieldKind })}>
                  {KINDS.map(([k, l]) => (
                    <option key={k} value={k}>
                      {l}
                    </option>
                  ))}
                </select>
              </label>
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
                  Pattern
                  <input value={field.pattern ?? ""} placeholder="[A-Z]{3}" onChange={(e) => update({ pattern: e.target.value || null })} />
                </label>
              )}
              {(field.kind === "reference" || field.kind === "reference_list") && (
                <label>
                  Links to
                  <select value={field.target_type ?? ""} onChange={(e) => update({ target_type: e.target.value || null })}>
                    <option value="">Any entry</option>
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
                  <legend>Options</legend>
                  {field.options.map((o, i) => (
                    <div key={i} className="option-row">
                      <input
                        aria-label={`Option ${i + 1} label`}
                        value={o.label}
                        onChange={(e) => {
                          const label = e.target.value;
                          const others = new Set(field.options.filter((_, j) => j !== i).map((x) => x.key));
                          const options = field.options.map((x, j) =>
                            j === i ? { label, key: savedOptions.has(x.key) ? x.key : unique(keyFrom(label) || "option", others) } : x,
                          );
                          update({ options });
                        }}
                      />
                      <button
                        type="button"
                        className="ghost icon"
                        aria-label={`Remove option ${i + 1}`}
                        onClick={() => update({ options: field.options.filter((_, j) => j !== i) })}
                      >
                        <Trash2 size={13} aria-hidden="true" />
                      </button>
                    </div>
                  ))}
                  <button type="button" className="ghost" onClick={() =>
                      update({ options: [...field.options, { key: unique("option", new Set(field.options.map((o) => o.key))), label: "" }] })
                    }>
                    <Plus size={13} aria-hidden="true" /> Add option
                  </button>
                </fieldset>
              )}
              <div className="checks">
                <label className="check">
                  <input type="checkbox" checked={field.required} onChange={(e) => update({ required: e.target.checked })} /> Required
                </label>
                <label className="check" title="Makes finding and sorting by this field fast">
                  <input type="checkbox" checked={field.indexed} onChange={(e) => update({ indexed: e.target.checked })} /> Searchable
                </label>
              </div>
              <button
                type="button"
                className="ghost danger"
                onClick={() => {
                  setDraft((d) => d.filter((f) => f.id !== field.id));
                  setSelected(null);
                }}
              >
                <Trash2 size={14} aria-hidden="true" /> Remove field
              </button>
            </>
          )}
        </div>

        <aside className="type-preview" aria-label="Preview">
          <div className="side-heading">Preview</div>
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
        <button type="button" className="ghost" aria-disabled={!dirty} onClick={() => dirty && load(info)}>
          Discard changes
        </button>
        <button type="button" className="primary" aria-disabled={!dirty} onClick={() => dirty && review_()}>
          Review and apply
        </button>
      </div>

      {review && (
        <div role="dialog" aria-label="Review changes" className="review" ref={reviewRef}>
          <p className="empty-title">These changes will be applied</p>
          <ul>
            {review.map((op, i) => (
              <li key={i}>
                {op.description}
                {op.entries_affected > 0 && (
                  <span className="muted">
                    {" "}
                    · {op.entries_affected} stored {op.entries_affected === 1 ? "version" : "versions"} change
                  </span>
                )}
              </li>
            ))}
          </ul>
          <p className="muted">A backup is made first when stored values change.</p>
          <div className="type-actions">
            <button type="button" className="ghost" onClick={() => setReview(null)}>
              Back
            </button>
            <button type="button" className="primary" onClick={apply}>
              Apply
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
