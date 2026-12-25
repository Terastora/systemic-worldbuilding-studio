import { Plus, RotateCcw, Trash2, X } from "lucide-react";
import { useState } from "react";
import type { CanonStatus, Related, RelationshipPatch, RelationshipType } from "./api";
import DateBox, { type DatesOf } from "./DateBox";
import { FieldInput, hasUnread, parse } from "./EntryEditor";
import { named } from "./shown";
import Strength from "./Strength";
import { T } from "./texts";

type SentenceProps = {
  /** `stored`: the values its hints are about; what is typed since isn't in them. */
  line: Related & { stored?: string };
  entryName: string;
  kind: RelationshipType | undefined;
  statuses: CanonStatus[];
  /** States already in use, offered again. */
  states: string[];
  of: DatesOf;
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
export function Sentence({ line: r, entryName, kind, statuses, states, of, refusal, onChange, onLeave, onRemove, onClose, onInherit }: SentenceProps) {
  const [more, setMore] = useState(true);
  /** Boxes that stay although they are empty again: one being cleared must not go away under the cursor. */
  const [asked, setAsked] = useState({ source: !!r.source, notes: !!r.notes });
  const [justAsked, setJustAsked] = useState("");
  /** A box that is only a button until it is wanted. */
  const later = (key: "source" | "notes", ask: string, box: React.ReactNode) =>
    asked[key] || r[key] ? box : (
      <button type="button" className="ghost ask-for" onClick={() => (setAsked({ ...asked, [key]: true }), setJustAsked(key))}>
        <Plus size={14} aria-hidden="true" /> {ask}
      </button>
    );
  const suggested = states.filter((s) => s !== r.status).slice(0, 6);
  const problems = (key: string) => r.problems.filter((p) => p.key === key).map((p) => p.message).join(" ");
  const problem = (key: string) => problems(key) && <span id={`rel-${key}-problem`} className="field-problem">{problems(key)}</span>;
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
        <DateBox
          of={of}
          end={key}
          value={r[key]}
          onChange={(text) => onChange({ [key]: text })}
          onAnew={() => onChange({ anew: [key] })}
          onBoth={r[key === "from" ? "to" : "from"] ? undefined : (from, to) => onChange({ from, to })}
          problem={problems("dates") ? "rel-dates-problem" : undefined}
          input={{ "aria-label": words, "data-first": key === "from" || undefined }}
        />
      </span>
    </>
  );
  const box = (label: string, value: string, patch: (v: string) => RelationshipPatch, rest: { placeholder?: string; list?: string; autoFocus?: boolean } = {}) => (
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
      <p className="hint date-hint">{T.relationships.dateHow}</p>
      {problem("dates")}
      {r.problems.filter((p) => !known.has(p.key)).map((p, i) => (
        <p key={i} className="field-problem">{p.message}</p>
      ))}
      {refusal && <p role="alert" className="field-problem">{refusal}</p>}
      {more && (
        <div className="more">
          <Strength value={r.strength} onChange={(strength) => onChange({ strength })} />
          <div className="stand">
            <label>
              {T.relationships.state}
              {box(T.relationships.state, r.status, (status) => ({ status }), { placeholder: T.relationships.stateHow, list: "rel-states" })}
              <datalist id="rel-states">
                {states.map((s) => (
                  <option key={s} value={s} />
                ))}
              </datalist>
            </label>
            {suggested.length > 0 && (
              <div className="used" role="group" aria-label={T.relationships.statesUsed}>
                {suggested.map((s) => (
                  <button key={s} type="button" onClick={() => onChange({ status: s })}>
                    {s}
                  </button>
                ))}
              </div>
            )}
          </div>
          <label>
            {T.common.canonStatus}
            <select aria-label={T.common.canonStatus} aria-describedby="rel-canon-means" value={r.canon_status} onChange={(e) => onChange({ canon_status: e.target.value })}>
              {(statuses.some((s) => s.key === r.canon_status) ? statuses : [...statuses, { key: r.canon_status, label: r.canon_status }]).map((s) => (
                <option key={s.key} value={s.key}>
                  {s.label}
                </option>
              ))}
            </select>
            <small id="rel-canon-means">{T.relationships.canonMeans[r.canon_status]}</small>
          </label>
          {fields.map((f) => {
            const bad = f.kind === "date" && hasUnread(parse(r.stored ?? r.metadata)[f.key]) ? "" : problems(`metadata.${f.key}`);
            return (
              <div key={f.id} className="kind-field">
                <label id={`${KIND_FIELD}${f.key}-label`} htmlFor={f.kind === "date" ? undefined : `${KIND_FIELD}${f.key}`}>
                  {f.label}
                </label>
                <FieldInput
                  prefix="rel-field"
                  f={f}
                  value={values[f.key]}
                  bad={!!bad}
                  of={of}
                  ed={{ targets: {}, setField: (k, v) => setValue(`${KIND_FIELD}${k}`, v) }}
                />
                {bad && <span id={`${KIND_FIELD}${f.key}-problem`} className="field-problem">{bad}</span>}
              </div>
            );
          })}
          <div className="wide later">
            {later("source", T.relationships.addSource, (
              <label>
                {T.relationships.sourceName}
                {box(T.relationships.sourceName, r.source, (source) => ({ source }), { placeholder: T.relationships.sourceHow, autoFocus: justAsked === "source" })}
              </label>
            ))}
            {later("notes", T.relationships.addNote, (
              <label>
                {T.relationships.notes}
                <textarea aria-label={T.relationships.notes} rows={2} autoFocus={justAsked === "notes"} value={r.notes} onChange={(e) => onChange({ notes: e.target.value })} />
              </label>
            ))}
          </div>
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
