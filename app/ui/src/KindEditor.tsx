import { ChevronRight, Plus, Trash2, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  type Category,
  type ChangeOp,
  deleteRelationshipType,
  errorMessage,
  type FieldDef,
  getEntry,
  getType,
  listEntries,
  previewRelationshipType,
  type RelationshipType,
  relationshipsOfKind,
  relationshipTypes,
  saveRelationshipType,
  type TypeInfo,
} from "./api";
import { Suggested } from "./AddRelationship";
import { nameOf as nameFrom, otherWay, pastOf } from "./kindWords";
import KindCards from "./KindCards";
import { blankKind } from "./readyKinds";
import { named } from "./shown";
import Terrain from "./Terrain";
import { T } from "./texts";
import { FieldRows, FieldSettings, type Keep, newField, newKeep, Review, useShownError } from "./TypeEditor";

/**
 * One side of a relationship, for "How it reads". `choices`: the entry's values, by field key. `said`: the core's words
 * for it, empty for a made-up pair.
 */
type Sample = { entry: { id: string; name: string; type: string; choices: Record<string, unknown> }; inverse: boolean; ended: boolean; other: string; said: string };

/** How many relationships are shown. */
const SHOWN = 4;

type Props = {
  keep?: Keep;
  /** Empty for a new kind. */
  kindId: string;
  timeline: string;
  types: Category[];
  onSaved: (kind: RelationshipType) => void;
  onDeleted: () => void;
};

/** A kind of relationship, drawn as the link it makes (#21). */
export default function KindEditor({ kindId, timeline, types, onSaved, onDeleted, keep: kept }: Props) {
  const [keep] = useState(() => kept ?? newKeep());
  const [saved, setSaved] = useState<RelationshipType | null>(kindId ? null : blankKind);
  const [draft, setDraft] = useState<RelationshipType | null>(kindId ? null : (keep.kind ?? blankKind));
  /** For a new kind: the ready-made ones are shown until one, or none, is chosen. */
  const [started, setStarted] = useState(!!kindId || !!keep.kind);
  const [kinds, setKinds] = useState<RelationshipType[] | null>(null);
  const [infos, setInfos] = useState<Record<string, TypeInfo>>({});
  const [selected, setSelected] = useState<string | null>(null);
  const [review, setReview] = useState<ChangeOp[] | null>(null);
  const [samples, setSamples] = useState<Sample[]>([]);
  const [others, setOthers] = useState<Sample["entry"][]>([]);
  const [error, setError] = useState<string | null>(null);
  const banner = useRef<HTMLParagraphElement>(null);
  const addRef = useRef<HTMLButtonElement>(null);
  const [saving, setSaving] = useState(false);
  /** The side whose list of types to add is open. */
  const [adding, setAdding] = useState<"source" | "target" | null>(null);
  const addType = useRef<Partial<Record<"source" | "target", HTMLButtonElement | null>>>({});
  // A preview that arrives after further typing is about something else.
  const latest = useRef(draft);
  latest.current = draft;
  const fail = (err: unknown) => setError(errorMessage(err));
  const load = (kind: RelationshipType) => {
    setSaved(kind);
    setDraft(keep.kind ?? kind);
    setReview(null);
    setError(null);
  };

  useEffect(() => {
    relationshipTypes()
      .then((all) => {
        setKinds(all ?? []);
        const kind = all?.find((k) => k.id === kindId);
        if (kind) load(kind);
      })
      .catch(fail);
  }, [kindId]);
  useEffect(() => {
    if (draft && saved) keep.kind = JSON.stringify(draft) === JSON.stringify(saved) ? undefined : draft;
  }, [draft, saved]);
  useEffect(() => setReview(null), [draft]);
  useShownError(error, banner);
  // Each type's parent and choice fields.
  const typeIds = types.map((t) => t.type_id).join("|");
  useEffect(() => {
    Promise.all(types.map((t) => getType(t.type_id)))
      .then((all) => setInfos(Object.fromEntries(all.filter(Boolean).map((t) => [t.id, t]))))
      .catch(fail);
  }, [typeIds]);

  const nameOf = (id: string) => types.find((t) => t.type_id === id)?.name ?? infos[id]?.name ?? id;
  /** The types `allowed` lets in, child types included; an empty list lets in all. */
  const family = (allowed: string[]) =>
    types
      .map((t) => t.type_id)
      .filter((id) => {
        // Bounded: an import could make types each other's parent.
        for (let at: string | null | undefined = id, n = 0; at && n < 64; at = infos[at]?.parent_type_id, n++) if (allowed.includes(at)) return true;
        return !allowed.length;
      });
  const bothSides = (k: RelationshipType) =>
    k.allowed_source_types.length && (k.allowed_target_types.length || !k.directed) ? family([...k.allowed_source_types, ...(k.directed ? k.allowed_target_types : [])]) : family([]);

  // "How it reads" shows the kind's relationships, or else two entries that could have one.
  const ready = !!saved && !saved.damaged && Object.keys(infos).length > 0;
  const sides = draft ? bothSides(draft) : [];
  useEffect(() => {
    if (!ready) return;
    let live = true;
    (async () => {
      const entryOf = async (id: string): Promise<Sample["entry"] | null> => {
        const e = await getEntry(timeline, id);
        if (!e) return null;
        let choices: Record<string, unknown> = {};
        try {
          choices = JSON.parse(e.attributes) ?? {};
        } catch {
          /* a damaged entry reads with the plain words */
        }
        return { id, name: e.name, type: e.type_id, choices };
      };
      const found: Sample[] = [];
      for (const pair of (saved!.id ? await relationshipsOfKind(timeline, saved!.id, SHOWN) : null) ?? []) {
        for (const inverse of [false, true]) {
          const [at, other] = inverse ? [pair.target, pair.source] : [pair.source, pair.target];
          const said = inverse ? pair.inverse : pair.forward;
          const past = saved!.wording[inverse && saved!.directed ? "inverse_past" : "forward_past"];
          const entry = (await entryOf(at.id)) ?? { id: at.id, name: at.name, type: "", choices: {} };
          found.push({ entry, inverse, ended: !!past && said === past, other: other.name, said });
        }
      }
      // Without any yet: one entry for each side.
      const lists: { type: string; id: string }[] = [];
      for (const type of found.length ? [] : sides) lists.push(...((await listEntries(timeline, type)) ?? []).map((e) => ({ type, id: e.id })));
      const on = (allowed: string[], but?: string) => {
        const types = family(allowed);
        return lists.find((c) => c.id !== but && types.includes(c.type))?.id;
      };
      const first = on(draft!.allowed_source_types);
      const second = on(draft!.directed ? draft!.allowed_target_types : draft!.allowed_source_types, first);
      const two = !first || !second ? [] : await Promise.all([first, second].map(entryOf));
      if (!live) return;
      setSamples(found);
      setOthers(two.filter((e) => e !== null));
    })().catch(fail);
    return () => {
      live = false;
    };
  }, [ready, saved, timeline, sides.join("|"), draft?.allowed_source_types.join("|"), draft?.allowed_target_types.join("|")]);

  if (!saved || !draft) return error ? <p role="alert" className="banner">{error}</p> : null;

  if (!started) {
    const choose = (kind: RelationshipType) => {
      setDraft(kind);
      setStarted(true);
    };
    return (
      <div className="kind-editor">
        {error && <p role="alert" className="banner">{error}</p>}
        {(kinds || error) && <KindCards kinds={kinds ?? []} onChoose={choose} />}
      </div>
    );
  }

  const remove = () => deleteRelationshipType(saved.id).then(onDeleted).catch(fail);
  const removeButton = (
    <button type="button" className="ghost" onClick={remove}>
      <Trash2 size={15} aria-hidden="true" /> {T.kinds.delete}
    </button>
  );
  // A damaged kind can't be read well enough to change.
  if (saved.damaged)
    return (
      <div className="kind-editor">
        <div className="type-head">
          <h1 className="type-name">{named(saved.name)}</h1>
          <span className="muted">{T.kinds.used(saved.used)}</span>
          <span className="spacer" />
          {saved.used === 0 && removeButton}
        </div>
        {error && <p role="alert" className="banner">{error}</p>}
        <p className="field-problem">{saved.damaged}</p>
      </div>
    );

  const dirty = !draft.id || JSON.stringify(draft) !== JSON.stringify(saved);
  const set = (patch: Partial<RelationshipType>) => {
    setError(null);
    setDraft((d) => d && { ...d, ...patch });
  };
  const wording = draft.wording;
  const setWording = (patch: Partial<RelationshipType["wording"]>) => set({ wording: { ...wording, ...patch } });

  // The words table: choice fields of the types on either side.
  const choiceFields = new Map<string, FieldDef>();
  for (const id of bothSides(draft)) for (const f of [...(infos[id]?.inherited.map((i) => i.field) ?? []), ...(infos[id]?.fields ?? [])]) if (f.kind === "enum") choiceFields.set(f.id, f);
  const by = wording.by_field;
  const byField = by ? choiceFields.get(by.field) : undefined;
  const setWord = (choice: string, side: "forward" | "inverse", value: string) =>
    by && setWording({ by_field: { ...by, words: { ...by.words, [choice]: { ...(by.words[choice] ?? { forward: "", inverse: "" }), [side]: value } } } });

  /** How it would read on a page: the core's words, or the same rules on unsaved wording. */
  const worded = (k: RelationshipType) => JSON.stringify([k.directed, k.forward_label, k.inverse_label, k.wording]);
  const phrase = (s: Sample) => {
    if (s.said && worded(draft) === worded(saved)) return s.said;
    const side = s.inverse && draft.directed ? "inverse" : "forward";
    const info = infos[s.entry.type];
    const field = by && [...(info?.inherited.map((i) => i.field) ?? []), ...(info?.fields ?? [])].find((f) => f.id === by.field);
    const choice = field && s.entry.choices[field.key];
    return (typeof choice === "string" && by!.words[choice]?.[side]) || (s.ended && wording[`${side}_past`]) || draft[`${side}_label`];
  };
  const shown: Sample[] = samples.length || others.length < 2 ? samples : [false, true].map((inverse) => ({ entry: others[inverse ? 1 : 0], inverse, ended: false, other: others[inverse ? 0 : 1].name, said: "" }));
  const reads = new Map<string, { name: string; words: string; with: string[] }>();
  for (const s of shown) {
    const words = phrase(s);
    const key = `${s.entry.id} ${words}`;
    const line = reads.get(key) ?? { name: s.entry.name, words, with: [] };
    line.with.push(named(s.other));
    reads.set(key, line);
  }

  const field = draft.fields.find((f) => f.id === selected) ?? null;
  const taken = new Set(draft.fields.filter((f) => f.id !== selected).map((f) => f.key));
  const forward = draft.forward_label || T.common.none;
  const inverse = draft.inverse_label || T.common.none;

  /** Who stands in the sentence: entries of the types, or made-up names. */
  const [one, two] = (shown.length > 1 ? [shown[0].entry, shown[1].entry] : [null, null]).map((e, i) => (e ? { id: e.id, name: named(e.name) } : { id: "", name: T.kinds.exampleNames[i] }));
  const person = (e: { id: string; name: string }) => (
    <span className="who">
      <span className="seal">
        <Terrain owner={e.id ? `entry:${e.id}` : `kind:${draft.id}`} seed={e.id || e.name} zoom={60} round />
      </span>
      {e.name}
    </span>
  );
  const setForward = (forward_label: string) =>
    set({ forward_label, ...(!draft.id && (!draft.name || draft.name === nameFrom(draft.forward_label)) && { name: nameFrom(forward_label) }) });

  const pole = (end: "source" | "target") => {
    const key = `allowed_${end}_types` as const;
    const allowed = draft[key];
    const children = family(allowed).filter((id) => allowed.length && !allowed.includes(id));
    const close = () => {
      setAdding(null);
      addType.current[end]?.focus();
    };
    const left = types.filter((t) => !allowed.includes(t.type_id));
    return (
      <div className="pole">
        <Terrain owner={allowed[0] ? `type:${allowed[0]}` : `kind:${draft.id}`} seed={allowed[0] ?? `${draft.id}${end}`} zoom={110} />
        <small>{draft.directed ? T.kinds.whoever(end === "source" ? forward : inverse) : T.kinds.sameTypes}</small>
        <div className="chips">
          {!allowed.length && <span className="chip">{T.kinds.anyType}</span>}
          {allowed.map((id) => (
            <span key={id} className="chip">
              {nameOf(id)}
              <button type="button" className="chip-remove" aria-label={T.kinds.removeType(nameOf(id))} onClick={() => (set({ [key]: allowed.filter((t) => t !== id) }), addType.current[end]?.focus())}>
                <X size={11} aria-hidden="true" />
              </button>
            </span>
          ))}
        </div>
        {children.length > 0 && <small>{T.kinds.childrenToo(children.map(nameOf).join(", "))}</small>}
        {/* A list of buttons, not a select: arrowing through a closed select would add each type passed. */}
        <div className="pole-add" onKeyDown={(e) => e.key === "Escape" && close()} onBlur={(e) => !e.currentTarget.contains(e.relatedTarget) && setAdding(null)}>
          <button
            type="button"
            ref={(b) => {
              addType.current[end] = b;
            }}
            aria-expanded={adding === end}
            onClick={() => setAdding(adding === end ? null : end)}
          >
            {T.kinds.addType}
          </button>
          {adding === end && (
            <ul>
              {left.map((t) => (
                <li key={t.type_id}>
                  <button type="button" className="ghost" onClick={() => (set({ [key]: [...allowed, t.type_id] }), close())}>
                    {t.name}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    );
  };

  const limit = (key: "max_sources" | "max_targets", words: string, label: string) => (
    <div className="rule">
      <span>
        {T.kinds.atOnce(words)}{" "}
        <select aria-label={label} value={draft[key] ?? ""} onChange={(e) => set({ [key]: e.target.value ? Number(e.target.value) : null })}>
          <option value="">{T.kinds.anyNumber}</option>
          {[...new Set([1, 2, 3, 4, 5, 6, draft[key] ?? 1])].map((n) => (
            <option key={n} value={n}>
              {T.kinds.atMost(n)}
            </option>
          ))}
        </select>
      </span>
    </div>
  );
  const check = (checked: boolean, onChange: (on: boolean) => void, words: string, how?: string, disabled?: boolean) => (
    <label className="rule">
      <input type="checkbox" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      <span>
        {words}
        {how && <small>{how}</small>}
      </span>
    </label>
  );
  const past = (side: "forward" | "inverse", label: string) => (
    <label className="past">
      <span>{draft[`${side}_label`] || T.common.none}</span>
      <Suggested label={label} suggestion={pastOf(draft[`${side}_label`])} placeholder={draft[`${side}_label`]} value={wording[`${side}_past`]} onChange={(v) => setWording({ [`${side}_past`]: v })} />
    </label>
  );
  /** A part that is folded away unless it had something set, with what is set in a line. */
  const part = (title: string, set: string[], none: string, open: boolean, body: React.ReactNode) => (
    <details open={open}>
      <summary>
        <ChevronRight size={16} aria-hidden="true" />
        <h2>{title}</h2>
        <span className={set.length ? "set" : undefined}>{set.join(" · ") || none}</span>
      </summary>
      <div>{body}</div>
    </details>
  );
  const pasts = (k: RelationshipType) => [k.wording.forward_past, ...(k.directed ? [k.wording.inverse_past] : [])].filter(Boolean);
  const rules = (k: RelationshipType) => [
    ...(k.acyclic ? [T.kinds.sumCircle] : []),
    ...(k.directed && k.max_targets ? [T.kinds.sumLimit(k.forward_label, k.max_targets)] : []),
    ...(k.max_sources ? [T.kinds.sumLimit(k.directed ? k.inverse_label : k.forward_label, k.max_sources)] : []),
    ...(k.source_must_exist ? [T.kinds.sumExists(k.forward_label)] : []),
    ...(k.directed && k.target_must_exist ? [T.kinds.sumExists(k.inverse_label)] : []),
  ];
  const save = () => {
    // The question goes at once, and there is no other until this one is saved: a new kind would be made twice.
    setReview(null);
    setSaving(true);
    saveRelationshipType(draft)
      .then((kind) => {
        keep.kind = undefined;
        load(kind);
        onSaved(kind);
      })
      .catch(fail)
      .finally(() => setSaving(false));
  };
  const discard = () => {
    keep.kind = undefined;
    keep.words = {};
    load(saved);
    setSelected(null);
    if (!draft.id) setStarted(false);
  };

  return (
    <div className="kind-editor">
      <div className="type-head">
        <input aria-label={T.kinds.name} data-needed className="type-name" placeholder={T.common.name} value={draft.name} onChange={(e) => set({ name: e.target.value })} />
        {draft.id && <span className="muted">{T.kinds.used(saved.used)}</span>}
        <span className="spacer" />
        {draft.id && removeButton}
      </div>
      {error && <p ref={banner} role="alert" tabIndex={-1} className="banner">{error}</p>}

      <section className="kind-sentence" aria-label={T.kinds.sentence}>
        <div className="line">
          {person(one)}
          <input aria-label={T.kinds.readsFirst} data-needed autoFocus={!kindId} autoComplete="off" placeholder={T.relationships.how} value={draft.forward_label} onChange={(e) => setForward(e.target.value)} />
          {person(two)}
        </div>
        {draft.directed && (
          <div className="line">
            {person(two)}
            <Suggested data-needed label={T.kinds.readsOther} suggestion={otherWay(draft.forward_label)} value={draft.inverse_label} onChange={(inverse_label) => set({ inverse_label })} />
            {person(one)}
          </div>
        )}
        {check(!draft.directed, (same) => set({ directed: !same, ...(same ? { acyclic: false } : draft.inverse_label === draft.forward_label && { inverse_label: "" }) }), T.kinds.same, T.kinds.sameHow)}
      </section>

      <h2>{T.kinds.between}</h2>
      <div className={`link-map${draft.directed ? "" : " one"}`}>
        {pole("source")}
        {draft.directed && pole("target")}
      </div>

      <div className="kind-more">
        {part(T.kinds.ended, pasts(draft), T.kinds.endedSame, !!pasts(saved).length, (
          <>
            {past("forward", T.kinds.past)}
            {draft.directed && past("inverse", T.kinds.pastOther)}
            <small>{T.kinds.endedHow}</small>
          </>
        ))}
        {part(T.kinds.rules, rules(draft), T.kinds.noRules, !!rules(saved).length, (
          <>
          {check(draft.acyclic, (acyclic) => set({ acyclic }), T.kinds.noCircle, T.kinds.noCircleHow(forward), !draft.directed)}
          {draft.directed && limit("max_targets", forward, T.kinds.howMany)}
          {limit("max_sources", draft.directed ? inverse : forward, draft.directed ? T.kinds.howManyOther : T.kinds.howMany)}
          {check(draft.source_must_exist, (v) => set({ source_must_exist: v }), T.kinds.mustExist(forward))}
          {draft.directed && check(draft.target_must_exist, (v) => set({ target_must_exist: v }), T.kinds.mustExist(inverse))}
          <small>{T.kinds.onlyRefused}</small>
          </>
        ))}
        {part(T.kinds.words, by ? [T.kinds.wordsBy(byField?.label ?? T.common.none)] : [], T.kinds.wordsSame, !!saved.wording.by_field, (
          <>
          {byField && (
            <table className="wording">
              <thead>
                <tr>
                  <th>{T.kinds.when(byField.label)}</th>
                  <th>{forward}</th>
                  {draft.directed && <th>{inverse}</th>}
                </tr>
              </thead>
              <tbody>
                {byField.options.map((o) => (
                  <tr key={o.key}>
                    <td>{o.label}</td>
                    {(draft.directed ? (["forward", "inverse"] as const) : (["forward"] as const)).map((side) => (
                      <td key={side}>
                        <input aria-label={T.kinds.wordFor(o.label, side === "forward" ? forward : inverse)} value={by!.words[o.key]?.[side] ?? ""} onChange={(e) => setWord(o.key, side, e.target.value)} />
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          {choiceFields.size || by ? (
            <>
              <p className="hint">{T.kinds.wordsHow}</p>
              <label className="pick">
                {T.kinds.changeField}
                <select
                  value={by?.field ?? ""}
                  onChange={(e) => {
                    const field = e.target.value;
                    if (by) keep.words[by.field] = by.words;
                    setWording({ by_field: field ? { field, words: keep.words[field] ?? {} } : null });
                  }}
                >
                  <option value="">{T.kinds.noField}</option>
                  {[...choiceFields.values()].map((f) => (
                    <option key={f.id} value={f.id}>
                      {f.label}
                    </option>
                  ))}
                  {by && !byField && <option value={by.field}>{T.common.none}</option>}
                </select>
              </label>
            </>
          ) : (
            <p className="side-empty">{T.kinds.noChoiceField}</p>
          )}
          </>
        ))}
        {part(T.kinds.records, draft.fields.length ? [T.kinds.recordsMore(draft.fields.map((f) => f.label).join(", "))] : [], T.kinds.recordsPlain, !!saved.fields.length, (
          <>
          <p className="side-empty">{T.kinds.always}</p>
          <ul className="tree" aria-label={T.type.fields}>
            <FieldRows fields={draft.fields} selected={selected} onSelect={setSelected} onChange={(fields) => set({ fields })} />
          </ul>
          <button
            type="button"
            ref={addRef}
            className="ghost"
            onClick={() => {
              const f = newField(new Set(draft.fields.map((x) => x.key)));
              set({ fields: [...draft.fields, f] });
              setSelected(f.id);
            }}
          >
            <Plus size={14} aria-hidden="true" /> {T.kinds.addField}
          </button>
          {field && (
            <div className="form">
              <FieldSettings
                handKeys={keep.handKeys}
                relationship
                field={field}
                saved={saved.fields.find((f) => f.id === field.id)}
                taken={taken}
                onChange={(patch) => set({ fields: draft.fields.map((f) => (f.id === field.id ? { ...f, ...patch } : f)) })}
                onRemove={() => {
                  set({ fields: draft.fields.filter((f) => f.id !== field.id) });
                  setSelected(null);
                  addRef.current?.focus();
                }}
              />
            </div>
          )}
          </>
        ))}
        {(samples.length > 0 || by) && reads.size > 0 && (
          <section>
            <h2>{T.kinds.howItReads}</h2>
            <ul className="reads" aria-label={T.kinds.howItReads}>
              {[...reads].map(([key, line]) => (
                <li key={key}>
                  {named(line.name)} {line.words || T.common.none} <b>{line.with.join(` ${T.kinds.and} `)}</b>
                </li>
              ))}
            </ul>
          </section>
        )}
      </div>

      <div className="type-actions">
        <button type="button" className="ghost" aria-disabled={!!draft.id && !dirty} onClick={discard}>
          {draft.id ? T.kinds.discard : T.kinds.chooseAgain}
        </button>
        <button
          type="button"
          className="primary"
          aria-disabled={!dirty || saving}
          onClick={() => {
            if (!dirty || saving) return;
            setError(null);
            // Nothing can depend on a new kind yet: there is nothing to review.
            if (!draft.id) return save();
            previewRelationshipType(draft)
              .then((ops) => latest.current === draft && setReview(ops))
              .catch(fail);
          }}
        >
          {draft.id ? T.type.reviewApply : T.kinds.make}
        </button>
      </div>

      {review && (
        <Review
          ops={review}
          affected={T.kinds.affected}
          none={T.kinds.nothing}
          onBack={() => setReview(null)}
          onApply={save}
        />
      )}
    </div>
  );
}
