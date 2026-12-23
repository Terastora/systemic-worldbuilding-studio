import { Plus, RotateCcw, Trash2, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  addRelationship,
  type CanonStatus,
  type Category,
  createEntry,
  type Entry,
  errorMessage,
  findEntries,
  getType,
  type LinkTarget,
  type Related,
  type RelationshipPatch,
  type RelationshipType,
} from "./api";
import { FieldInput, parse } from "./EntryEditor";
import { named } from "./shown";
import Terrain from "./Terrain";
import { T } from "./texts";

type SentenceProps = {
  line: Related;
  entryName: string;
  kind: RelationshipType | undefined;
  statuses: CanonStatus[];
  /** States already in use, offered again. */
  states: string[];
  yearDays: number;
  /** A save or an action on this line that was refused. */
  refusal?: string;
  onChange: (patch: RelationshipPatch) => void;
  /** A box was left: what waits is saved. */
  onLeave: () => void;
  onRemove: () => void;
  onClose: () => void;
  /** Only where this timeline has its own version. */
  onInherit?: () => void;
};

/** A relationship opened for editing: a sentence with blanks. */
export function Sentence({ line: r, entryName, kind, statuses, states, yearDays, refusal, onChange, onLeave, onRemove, onClose, onInherit }: SentenceProps) {
  const [more, setMore] = useState(true);
  const problems = (key: string) => r.problems.filter((p) => p.key === key).map((p) => p.message).join(" ");
  const problem = (key: string) => problems(key) && <span id={`rel-${key}-problem`} className="field-problem">{problems(key)}</span>;
  const described = (...keys: string[]) => {
    const ids = keys.filter(problems).map((k) => `rel-${k}-problem`);
    return ids.length ? { "aria-invalid": true, "aria-describedby": ids.join(" ") } : {};
  };
  const values = parse(r.metadata);
  const setValue = (key: string, v: unknown) => {
    const next = { ...values };
    if (v === undefined) delete next[key.slice(KIND_FIELD.length)];
    else next[key.slice(KIND_FIELD.length)] = v;
    onChange({ metadata: JSON.stringify(next) });
  };
  const fields = kind?.fields ?? [];
  const known = new Set(["from", "to", "dates", ...fields.map((f) => `metadata.${f.key}`)]);
  const end = (key: "from" | "to", words: string) => (
    <>
      <span className="word">{words.toLowerCase()}</span>
      <span className="blank">
        <input aria-label={words} data-first={key === "from" || undefined} {...described(key, "dates")} value={r[key]} onChange={(e) => onChange({ [key]: e.target.value })} />
        {problem(key)}
      </span>
    </>
  );
  const box = (label: string, value: string, patch: (v: string) => RelationshipPatch, rest: { placeholder?: string; list?: string } = {}) => (
    <input aria-label={label} value={value} {...rest} onChange={(e) => onChange(patch(e.target.value))} />
  );
  return (
    <div className="sentence" onBlur={onLeave} onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), onClose())}>
      <div className="line">
        <span>{named(entryName)}</span>
        <span>{r.phrase}</span>
        <span className="who">{named(r.other.name)}</span>
        {end("from", T.common.from)}
        {end("to", T.common.to)}
      </div>
      <p className="hint">{T.relationships.dateHow}</p>
      {problem("dates")}
      {r.problems.filter((p) => !known.has(p.key)).map((p, i) => (
        <p key={i} className="field-problem">{p.message}</p>
      ))}
      {refusal && <p role="alert" className="field-problem">{refusal}</p>}
      {more && (
        <div className="more">
          <label>
            {T.common.canonStatus}
            <select value={r.canon_status} onChange={(e) => onChange({ canon_status: e.target.value })}>
              {(statuses.some((s) => s.key === r.canon_status) ? statuses : [...statuses, { key: r.canon_status, label: r.canon_status }]).map((s) => (
                <option key={s.key} value={s.key}>
                  {s.label}
                </option>
              ))}
            </select>
          </label>
          <label>
            {T.relationships.state}
            {box(T.relationships.state, r.status, (status) => ({ status }), { placeholder: T.relationships.stateHow, list: "rel-states" })}
            <datalist id="rel-states">
              {states.map((s) => (
                <option key={s} value={s} />
              ))}
            </datalist>
          </label>
          <label>
            {T.relationships.strengthName}
            {/* A number, not its text: React then leaves a half-typed "1.0" or "-0" as it stands. */}
            <input type="number" aria-label={T.relationships.strengthName} placeholder={T.relationships.strengthHow} value={r.strength ?? ""} onChange={(e) => onChange({ strength: e.target.value === "" ? null : Number(e.target.value) })} />
          </label>
          {fields.map((f) => (
            <div key={f.id} className="kind-field">
              <label id={`${KIND_FIELD}${f.key}-label`} htmlFor={f.kind === "date" ? undefined : `${KIND_FIELD}${f.key}`}>
                {f.label}
              </label>
              <FieldInput
                prefix="rel-field"
                f={f}
                value={values[f.key]}
                bad={!!problems(`metadata.${f.key}`)}
                ed={{ yearDays, targets: {}, setField: (k, v) => setValue(`${KIND_FIELD}${k}`, v) }}
              />
              {problems(`metadata.${f.key}`) && <span id={`${KIND_FIELD}${f.key}-problem`} className="field-problem">{problems(`metadata.${f.key}`)}</span>}
            </div>
          ))}
          <label className="wide">
            {T.relationships.sourceName}
            {box(T.relationships.sourceName, r.source, (source) => ({ source }), { placeholder: T.relationships.sourceHow })}
          </label>
          <label className="wide">
            {T.relationships.notes}
            <textarea aria-label={T.relationships.notes} rows={2} value={r.notes} onChange={(e) => onChange({ notes: e.target.value })} />
          </label>
        </div>
      )}
      <footer>
        <button type="button" className="ghost danger" onClick={(e) => e.detail > 1 || onRemove()}>
          <Trash2 size={14} aria-hidden="true" /> {T.relationships.remove}
        </button>
        {onInherit && (
          <button type="button" className="ghost" onClick={onInherit}>
            <RotateCcw size={14} aria-hidden="true" /> {T.relationships.backToParent}
          </button>
        )}
        <span className="spacer" />
        <button type="button" className="ghost" aria-expanded={more} onClick={() => setMore(!more)}>
          {more ? T.relationships.fewer : T.relationships.more}
        </button>
        <button type="button" onClick={onClose}>
          <X size={14} aria-hidden="true" /> {T.common.close}
        </button>
      </footer>
    </div>
  );
}

/** In front of the ids of a kind's own boxes, which must not meet the entry's. */
const KIND_FIELD = "rel-field-";

/** Below the edge of the window it would be missed. */
const reveal = (e: HTMLElement | null) => e?.scrollIntoView?.({ block: "nearest" });

export type Phrase = { kind: string; inverse: boolean };
type Option = { key: string; id?: string; type?: string; name: string; says?: string };
type AddingProps = {
  timeline: string;
  entry: Entry;
  types: Category[];
  kinds: RelationshipType[];
  /** "Add another like this": only who is left to choose. */
  preset: Phrase | null;
  /** How a kind reads from this entry's side. */
  reads: (kind: RelationshipType, inverse: boolean) => string;
  flush: () => Promise<void>;
  /** `wanted`: the block that asked is still there. */
  onAdded: (added: Related, wanted: boolean) => void;
  /** An entry was made on the way. */
  onMade: () => void;
  onCancel: () => void;
  onNewKind: () => void;
};

/** A relationship being added: how it reads from here, then who. */
export function Adding({ timeline, entry, types, kinds, preset, reads, flush, onAdded, onMade, onCancel, onNewKind }: AddingProps) {
  const [chosen, setChosen] = useState<Phrase | null>(preset);
  /** The entry's type and its parent types. */
  const [family, setFamily] = useState<string[] | null>(null);
  const [text, setText] = useState("");
  /** `of`: the phrase and the words they answer. */
  const [found, setFound] = useState<{ of: string; list: LinkTarget[] }>({ of: "", list: [] });
  const [hit, setHit] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const busy = useRef(false);
  /** Enter was pressed before the matches for what is typed had come. */
  const enter = useRef(false);
  /** An entry made for a relationship that was then refused: used again, not made twice. */
  const made = useRef<{ key: string; id: string } | null>(null);
  const phrases = useRef<HTMLDivElement>(null);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => void (alive.current = false);
  }, []);

  useEffect(() => {
    let live = true;
    (async () => {
      const all = [entry.type_id];
      // Bounded: an import could make types each other's parent.
      for (let at = entry.type_id; all.length < 64; ) {
        const parent = (await getType(at))?.parent_type_id;
        if (!parent || all.includes(parent)) break;
        all.push((at = parent));
      }
      if (live) setFamily(all);
    })().catch((err) => live && setError(errorMessage(err)));
    return () => {
      live = false;
    };
  }, [entry.type_id]);
  useEffect(() => {
    if (family && !chosen) phrases.current?.querySelector("button")?.focus();
  }, [family]);

  const fits = (allowed: string[]) => !allowed.length || !!family?.some((t) => allowed.includes(t));
  const offered = !family
    ? []
    : kinds
        .filter((k) => !k.damaged)
        .flatMap((k) => [...(fits(k.allowed_source_types) ? [{ kind: k, inverse: false }] : []), ...(k.directed && fits(k.allowed_target_types) ? [{ kind: k, inverse: true }] : [])]);
  const kind = chosen && kinds.find((k) => k.id === chosen.kind);
  const allowed = !kind ? [] : chosen!.inverse || !kind.directed ? kind.allowed_source_types : kind.allowed_target_types;
  const typeName = (id: string) => types.find((t) => t.type_id === id)?.name ?? id;

  const asked = `${chosen?.kind} ${chosen?.inverse} ${text}`;
  useEffect(() => {
    if (!chosen || !text.trim()) return;
    let live = true;
    findEntries(timeline, text, allowed)
      .catch(() => [])
      .then((list) => {
        if (!live) return;
        setFound({ of: asked, list: list ?? [] });
        setHit(0);
      });
    return () => {
      live = false;
    };
  }, [text, chosen, timeline, allowed.join("|")]);
  const fresh = found.of === asked;
  const options: Option[] = !text.trim()
    ? []
    : [
        ...(fresh ? found.list : []).map((t) => ({ key: t.id, id: t.id, name: named(t.name), says: t.type_name })),
        // With no list of allowed types, a new one is of the page's own type.
        ...(allowed.length ? allowed : [entry.type_id]).map((type) => ({ key: `new ${type}`, type, name: T.relationships.newEntry(typeName(type), text.trim()) })),
      ];

  const choose = async (o: Option) => {
    if (busy.current || !chosen) return;
    busy.current = true;
    setError(null);
    try {
      await flush();
      let other = o.id;
      if (!other) {
        const key = `${o.key} ${text.trim()}`;
        if (made.current?.key !== key) {
          made.current = { key, id: (await createEntry(o.type!, timeline, text.trim())).id };
          onMade();
        }
        other = made.current.id;
      }
      if (!alive.current) return;
      const added = await addRelationship(timeline, entry.id, chosen.kind, chosen.inverse, other);
      onAdded(added, alive.current);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      busy.current = false;
    }
  };
  useEffect(() => {
    if (!enter.current || !fresh) return;
    enter.current = false;
    if (options[0]?.id) void choose(options[0]);
  }, [found]);

  return (
    <div className="sentence adding" onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), onCancel())}>
      <div ref={phrases} className="phrases" role="group" aria-label={T.relationships.howRelated}>
        {offered.map(({ kind: k, inverse }) => (
          <button key={`${k.id} ${inverse}`} type="button" aria-pressed={chosen?.kind === k.id && chosen.inverse === inverse} onClick={() => setChosen({ kind: k.id, inverse })}>
            {reads(k, inverse)}
          </button>
        ))}
        <button type="button" className="new" onClick={onNewKind}>
          <Plus size={14} aria-hidden="true" /> {T.relationships.newKind}
        </button>
      </div>
      {kind && (
        <>
          <div className="line">
            <span>{named(entry.name)}</span>
            <span>{reads(kind, chosen!.inverse)}</span>
            {/* Keyed: choosing another phrase puts the cursor back here. */}
            <input
              key={`${chosen!.kind} ${chosen!.inverse}`}
              autoFocus
              role="combobox"
              aria-label={T.relationships.who}
              aria-autocomplete="list"
              aria-expanded={options.length > 0}
              aria-controls="rel-matches"
              aria-activedescendant={options[hit] ? `rel-match-${hit}` : undefined}
              autoComplete="off"
              placeholder={T.relationships.who}
              value={text}
              onChange={(e) => {
                enter.current = false;
                setText(e.target.value);
                setError(null);
              }}
              onKeyDown={(e) => {
                if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                  e.preventDefault();
                  setHit((h) => (h + (e.key === "ArrowDown" ? 1 : options.length - 1)) % (options.length || 1));
                } else if (e.key === "Enter") {
                  e.preventDefault();
                  if (!fresh) enter.current = true;
                  else if (options[hit]) void choose(options[hit]);
                }
              }}
            />
          </div>
          <div className="finder matches">
            <ul id="rel-matches" role="listbox" aria-label={T.body.matches}>
              {options.map((o, i) => (
                <li
                  key={o.key}
                  id={`rel-match-${i}`}
                  role="option"
                  aria-selected={i === hit}
                  onMouseDown={(e) => {
                    e.preventDefault();
                    void choose(o);
                  }}
                >
                  {o.id ? (
                    <span className="seal">
                      <Terrain owner={`entry:${o.id}`} seed={o.id} zoom={60} round />
                    </span>
                  ) : (
                    <Plus size={14} aria-hidden="true" />
                  )}
                  <span className="entry-name">{o.name}</span>
                  {o.says && <small>{o.says}</small>}
                </li>
              ))}
            </ul>
            {allowed.length > 0 && <p>{T.relationships.onlyTypes(allowed.map(typeName).join(", "))}</p>}
          </div>
        </>
      )}
      {error && <p ref={reveal} role="alert" className="banner">{error}</p>}
      <footer>
        <small>{T.relationships.savedOnce}</small>
        <span className="spacer" />
        <button type="button" className="ghost" onClick={onCancel}>
          {T.common.cancel}
        </button>
      </footer>
    </div>
  );
}
