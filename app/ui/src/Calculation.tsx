import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { checkCalculation, errorMessage, type FieldDef } from "./api";
import type { Calculation } from "./bindings/Calculation";
import type { Checked } from "./bindings/Checked";
import type { Example } from "./bindings/Example";
import type { Mistake } from "./bindings/Mistake";
import type { Offer } from "./bindings/Offer";
import type { Phrase } from "./bindings/Phrase";
import type { TypeInfo } from "./bindings/TypeInfo";
import { chosenOf, COMPARED, compared, conditions, first, firstCondition, isNumber, make, ofSort, type Recipe, RECIPES, single, unquoted, quoted } from "./recipes";
import { named } from "./shown";
import Terrain from "./Terrain";
import { T } from "./texts";

/** What the core says about a calculation, and the text it was about. */
export type Tried = Checked & { id: string; text: string };

/** Tries the calculated field while it is being changed, and again when the stored type (`info`) is another, like with a new parent. An answer to an older text doesn't count. */
export function useTried(timeline: string, typeId: string, info: TypeInfo | null, draft: FieldDef[], field: FieldDef | null): Tried | null {
  const [tried, setTried] = useState<Tried | null>(null);
  const id = field?.kind === "calculated" ? field.id : null;
  const all = JSON.stringify(draft);
  const last = useRef(id);
  useEffect(() => {
    // The author stops typing for a moment; another field is shown at once.
    const wait = last.current === id && tried ? 300 : 0;
    last.current = id;
    if (!id) return;
    let live = true;
    const text = field!.calculation?.expression ?? "";
    const timer = setTimeout(() => {
      checkCalculation(timeline, typeId, draft, id)
        .catch((err): Checked => ({ mistakes: [{ start: 0, end: 0, message: errorMessage(err), instead: null }], reads: [], examples: [], offers: [] }))
        .then((checked) => live && checked && setTried({ ...checked, id, text }));
    }, wait);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [timeline, typeId, info, id, all]);
  return tried?.id === id ? tried : null;
}

export const Reads = ({ reads }: { reads: Phrase[] }) => reads.map((p, i) => (p.name ? <b key={i}>{p.text}</b> : p.text));

type Props = {
  field: FieldDef;
  tried: Tried | null;
  writing: boolean;
  onWriting: (writing: boolean) => void;
  onChange: (calculation: Calculation) => void;
  /** The entry the preview shows. */
  at: string | undefined;
  onPick: (id: string) => void;
};

/** How a calculated field is worked out: chosen from ready-made sentences, or written by hand. */
export function CalculationSettings({ field, tried, writing, onWriting, onChange, at, onPick }: Props) {
  const c = field.calculation;
  const chosen = chosenOf(c);
  const offers = tried?.offers ?? [];
  // A new one starts with the first sentence, which every type can fill.
  useEffect(() => {
    if (!c && tried?.offers.length) onChange(make("between", first("between", tried.offers)));
  }, [c, tried]);
  const nothingFits = chosen && !chosen.blanks[0] ? T.calc.missing[chosen.recipe as Recipe] : "";
  // Since then the type may have got a field for it.
  useEffect(() => {
    const blanks = nothingFits && !writing && tried ? first(chosen!.recipe as Recipe, tried.offers) : [];
    if (blanks[0]) onChange(make(chosen!.recipe as Recipe, blanks));
  }, [nothingFits, writing, tried]);
  const mistake = c?.expression ? tried?.mistakes[0] : undefined;
  const now = tried?.text === c?.expression;
  const unfinished = !!chosen && !c!.expression && !nothingFits;
  return (
    <>
      <div className="calc-how">
        <h3 id="calc-how">{T.calc.how}</h3>
        <span className="segmented" role="group" aria-labelledby="calc-how">
          <button type="button" aria-pressed={!writing} onClick={() => onWriting(false)}>
            {T.calc.choose}
          </button>
          <button type="button" aria-pressed={writing} onClick={() => onWriting(true)}>
            {T.calc.write}
          </button>
        </span>
      </div>
      {writing ? (
        <Written text={c?.expression ?? ""} tried={tried} now={now} onChange={(expression) => onChange({ expression })} />
      ) : (
        <>
          {c?.expression && !chosen && <p className="muted">{T.calc.byHand}</p>}
          <div className="recipes" role="group" aria-label={T.calc.recipes}>
            {RECIPES.map((r) => (
              <button key={r} type="button" className="recipe" aria-pressed={chosen?.recipe === r} onClick={() => chosen?.recipe !== r && tried && onChange(make(r, first(r, offers)))}>
                <b>{T.calc.recipe[r][0]}</b>
                <small>{T.calc.recipe[r][1]}</small>
              </button>
            ))}
          </div>
          {chosen && (nothingFits ? (
            <p className="muted">{nothingFits}</p>
          ) : (
            <Sentence recipe={chosen.recipe as Recipe} blanks={chosen.blanks} offers={offers} onChange={(blanks) => onChange(make(chosen.recipe as Recipe, blanks))} />
          ))}
          {mistake && <Wrong mistake={mistake} />}
        </>
      )}
      {tried && c?.expression && !mistake && <Results field={field} examples={tried.examples} at={at} onPick={onPick} />}
      {((writing && mistake) || unfinished) && (
        <div className="results">
          <h3>{T.calc.results}</h3>
          <p>{unfinished ? T.calc.fill : T.calc.afterwards}</p>
        </div>
      )}
    </>
  );
}

function Wrong({ mistake, instead, onUse }: { mistake: Mistake; instead?: string; onUse?: () => void }) {
  return (
    <div className="calc-error">
      {/* Told once the typing stops, without breaking in. */}
      <p id="calc-error" role="status">{mistake.message}</p>
      {onUse && instead && (
        <button type="button" onClick={onUse}>
          {T.calc.useInstead(instead)}
        </button>
      )}
    </div>
  );
}

// ---- Chosen ----

type Choice = [value: string, label: string];

/** A list in the middle of a sentence, only as wide as what it shows. */
function Pick({ label, value, choices, onChange }: { label: string; value: string; choices: Choice[]; onChange: (value: string) => void }) {
  const known = choices.some(([v]) => v === value);
  return (
    <select aria-label={label} value={value} onChange={(e) => onChange(e.target.value)}>
      {!known && <option value={value}>{value}</option>}
      {choices.map(([v, l]) => (
        <option key={v} value={v}>
          {l}
        </option>
      ))}
    </select>
  );
}

/** A number typed into a sentence. What can't be read yet leaves the blank empty. */
function NumberBox({ label, value, whole, onChange }: { label: string; value: string; whole?: boolean; onChange: (value: string) => void }) {
  const [typed, setTyped] = useState(value);
  useEffect(() => {
    if (value) setTyped(value);
  }, [value]);
  return (
    <input
      aria-label={label}
      inputMode={whole ? "numeric" : "decimal"}
      size={Math.max(2, typed.length)}
      value={typed}
      onChange={(e) => {
        const text = e.target.value.trim().replace(",", ".");
        setTyped(e.target.value);
        onChange(isNumber(text) && text.length < 16 && !(whole && text.includes(".")) ? text : "");
      }}
    />
  );
}

const TextBox = ({ label, value, onChange }: { label: string; value: string; onChange: (piece: string) => void }) => (
  <input aria-label={label} size={Math.max(3, value.length)} value={value} onChange={(e) => onChange(quoted(e.target.value))} />
);

/** The chosen calculation as a sentence, each blank a list of what fits. */
function Sentence({ recipe, blanks: b, offers, onChange }: { recipe: Recipe; blanks: string[]; offers: Offer[]; onChange: (blanks: string[]) => void }) {
  // While the number is being typed anew, the sign beside it stays.
  const last = useRef("<");
  const put = (i: number, piece: string) => onChange(b.map((x, j) => (j === i ? piece : x)));
  const choices = (...sorts: string[]) => ofSort(offers, ...sorts).map((o): Choice => [o.text, o.label]);
  const ofWords = (words: Record<string, string>) => Object.entries(words) as Choice[];
  const numberOr = (i: number, label: string) => {
    const own = !choices("number").some(([v]) => v === b[i]);
    return (
      <>
        <Pick label={label} value={own ? "" : b[i]} choices={[...choices("number"), ["", T.calc.aNumber]]} onChange={(v) => put(i, v || "1")} />
        {own && <> <NumberBox label={T.calc.blank.number} value={b[i]} onChange={(v) => put(i, v)} /></>}
      </>
    );
  };
  const parts = () => {
    switch (recipe) {
      case "between":
        return (
          <>
            {T.calc.between[0]} <Pick label={T.calc.blank.unit} value={b[0]} choices={ofWords(T.calc.units)} onChange={(v) => put(0, v)} /> {T.calc.between[1]}{" "}
            <Pick label={T.calc.blank.from} value={b[1]} choices={choices("date")} onChange={(v) => put(1, v)} /> {T.calc.between[2]}{" "}
            <Pick label={T.calc.blank.to} value={b[2]} choices={choices("date")} onChange={(v) => put(2, v)} />
          </>
        );
      case "inYear":
        return (
          <>
            {T.calc.inYear[0]} <Pick label={T.calc.blank.from} value={b[0]} choices={choices("date")} onChange={(v) => put(0, v)} /> {T.calc.inYear[1]}{" "}
            <NumberBox whole label={T.calc.blank.year} value={b[1]} onChange={(v) => put(1, v)} />
          </>
        );
      case "reckon":
        return (
          <>
            <Pick label={T.calc.blank.first} value={b[0]} choices={choices("number")} onChange={(v) => put(0, v)} /> <Pick label={T.calc.blank.sign} value={b[1]} choices={ofWords(T.calc.signs)} onChange={(v) => put(1, v)} />{" "}
            {numberOr(2, T.calc.blank.second)}
          </>
        );
      case "count": {
        const list = offers.find((o) => o.text === b[0]);
        const some = (text: string) => `${b[0]}.filter(x, ${text})`;
        const which: Choice[] = [[b[0], T.calc.all], ...(list ? conditions(list) : []).map((c): Choice => [some(c.text), T.calc.where(c.label, c.option)])];
        return (
          <>
            {T.calc.count} <Pick label={T.calc.blank.list} value={b[0]} choices={choices("list")} onChange={(v) => onChange([v, v])} />{" "}
            {which.length > 1 && <Pick label={T.calc.blank.which} value={b[1]} choices={which} onChange={(v) => put(1, v)} />}
          </>
        );
      }
      case "take": {
        const link = offers.find((o) => o.text === b[0]);
        const inner = (link?.within ?? []).filter(single).map((o): Choice => [b[0] + o.text, o.label]);
        const there = b[1].slice(b[0].length);
        return (
          <>
            {T.calc.take[0]} <Pick label={T.calc.blank.what} value={b[1]} choices={inner} onChange={(v) => put(1, v)} /> {T.calc.take[1]}{" "}
            <Pick
              label={T.calc.blank.link}
              value={b[0]}
              choices={choices("entry")}
              onChange={(v) => {
                // The same thing of the other entry, if that has it.
                const fits = offers.find((o) => o.text === v)?.within.some((o) => single(o) && o.text === there);
                onChange([v, `${v}${fits ? there : "._name"}`]);
              }}
            />
          </>
        );
      }
      case "either": {
        const about = offers.find((o) => o.text === b[0]);
        const [is, isnt] = about?.sort === "yes_no" ? [b[0], `!${b[0]}`] : [`has(${b[0]})`, `!has(${b[0]})`];
        const { sign, value } = compared(b[0], b[1]);
        if (sign) last.current = sign;
        const signs = about?.sort === "number" ? COMPARED : about?.sort === "choice" && about.options.length ? ["==", "!="] : [];
        const start = about?.sort === "choice" ? quoted(about.options[0]?.key ?? "") : "10";
        const ways: Choice[] = [...signs.map((s): Choice => [s, T.calc.compared[s]]), [is, about?.sort === "yes_no" ? T.calc.isYes : T.calc.filled], [isnt, about?.sort === "yes_no" ? T.calc.isNo : T.calc.notFilled]];
        const compare = (s: string, v: string) => put(1, v && `${b[0]} ${s} ${v}`);
        return (
          <>
            {T.calc.either[0]}{" "}
            <Pick
              label={T.calc.blank.about}
              value={b[0]}
              choices={offers.filter(single).map((o) => [o.text, o.label])}
              onChange={(v) => {
                const o = offers.find((o) => o.text === v);
                if (o) onChange([v, firstCondition(o), b[2], b[3]]);
              }}
            />{" "}
            <Pick label={T.calc.blank.compare} value={signs.length && (sign || !b[1]) ? sign || last.current : b[1]} choices={ways} onChange={(v) => (signs.includes(v) ? compare(v, value || start) : put(1, v))} />
            {signs.length > 0 && (sign || !b[1]) && (
              <>
                {" "}
                {about?.sort === "choice" ? (
                  <Pick label={T.calc.blank.with} value={value} choices={about.options.map((o) => [quoted(o.key), o.label])} onChange={(v) => compare(sign, v)} />
                ) : (
                  <NumberBox label={T.calc.blank.with} value={value} onChange={(v) => compare(sign || last.current, v)} />
                )}
              </>
            )}
            {T.calc.either[1]} <TextBox label={T.calc.blank.then} value={unquoted(b[2]) ?? ""} onChange={(v) => put(2, v)} />
            {T.calc.either[2]} <TextBox label={T.calc.blank.otherwise} value={unquoted(b[3]) ?? ""} onChange={(v) => put(3, v)} />
          </>
        );
      }
    }
  };
  return <p className="calc-sentence">{parts()}</p>;
}

// ---- Written ----

const WORDS = /"(?:[^"\\]|\\.)*"?|'(?:[^'\\]|\\.)*'?|\b(?:has|count|sum|years|days|year|inYear|filter|exists|all|map)(?=\s*\()/g;

/** The text in pieces, with what each is: a function, a text, or part of a mistake. */
export function coloured(text: string, mistakes: Mistake[]): { text: string; as: string }[] {
  const as = Array.from({ length: text.length }, () => "");
  for (const m of text.matchAll(WORDS)) as.fill(/^["']/.test(m[0]) ? "quote" : "word", m.index, m.index + m[0].length);
  for (const m of mistakes) as.fill("wrong", m.start, m.end);
  const pieces: { text: string; as: string }[] = [];
  as.forEach((a, i) => {
    const last = pieces[pieces.length - 1];
    if (last?.as === a) last.text += text[i];
    else pieces.push({ text: text[i], as: a });
  });
  // Something is missing at the end: there is nothing to underline but the place.
  if (mistakes.some((m) => m.start === m.end && m.start >= text.length)) pieces.push({ text: "  ", as: "wrong" });
  return pieces;
}

function Written({ text, tried, now, onChange }: { text: string; tried: Tried | null; now: boolean; onChange: (text: string) => void }) {
  const box = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => box.current?.setSelectionRange(text.length, text.length), []);
  const mistakes = text ? (tried?.mistakes ?? []) : [];
  const mistake = mistakes[0];
  /** As if typed, so that Ctrl+Z in the box takes it back. */
  const type = (piece: string, start?: number, end?: number) => {
    const el = box.current!;
    el.focus();
    if (start !== undefined) el.setSelectionRange(start, end!);
    if (document.execCommand?.("insertText", false, piece)) return;
    onChange(el.value.slice(0, el.selectionStart) + piece + el.value.slice(el.selectionEnd));
  };
  const instead = now ? mistake?.instead : undefined;
  // A field by its label, as everywhere else; anything else as it is written.
  const byLabel = tried?.offers.find((o) => o.text === `entry.${instead}` || o.text === `entry${instead}`)?.label;
  return (
    <div className="calc-write">
      <div className={`expr${mistake ? " bad" : ""}`}>
        <pre aria-hidden="true">
          {coloured(text, now ? mistakes : []).map((p, i) => (
            <span key={i} className={p.as || undefined}>
              {p.text}
            </span>
          ))}{" "}
        </pre>
        <textarea ref={box} aria-label={T.calc.text} aria-invalid={!!mistake} aria-describedby={mistake ? "calc-error" : "calc-reads"} placeholder={T.calc.example} spellCheck={false} autoCapitalize="off" autoCorrect="off" value={text} onChange={(e) => onChange(e.target.value)} />
      </div>
      {mistake && <Wrong mistake={mistake} instead={byLabel ?? instead ?? undefined} onUse={instead ? () => type(instead, mistake.start, mistake.end) : undefined} />}
      {!mistake && !!tried?.reads.length && text && (
        <p className="reads-as" id="calc-reads">
          <small>{T.calc.reads}</small> <Reads reads={tried.reads} />
        </p>
      )}
      {!!tried?.offers.length && (
        <div className="insert" role="group" aria-labelledby="calc-put">
          <small id="calc-put">{T.calc.putIn}</small>
          {tried.offers.map((o) => (
            <button key={o.text} type="button" onClick={() => type(o.sort === "entry" ? `${o.text}._name` : o.sort === "list" ? `count(${o.text})` : o.text)}>
              {o.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

// ---- Results ----

function Results({ field, examples, at, onPick }: { field: FieldDef; examples: Example[]; at: string | undefined; onPick: (id: string) => void }) {
  const shown = examples.map((e) => ({ ...e, c: e.calculated.find((c) => c.key === field.key) }));
  return (
    <div className="results">
      <h3 id="calc-results">{T.calc.results}</h3>
      {shown.length === 0 && <p>{T.calc.noEntries}</p>}
      <ul aria-labelledby="calc-results">
        {shown.map(({ id, name, c }) => (
          <li key={id} className={`result${id === at ? " at" : ""}${c?.shown ? "" : " none"}`}>
            <span className="seal">
              <Terrain owner={`entry:${id}`} seed={id} zoom={60} />
            </span>
            <button type="button" className="who" aria-pressed={id === at} onClick={() => onPick(id)}>
              {named(name)}
            </button>
            <span className="val">{c?.shown || (c?.needs.length ? T.calc.needs(c.needs) : c?.how || T.calc.emptyText)}</span>
          </li>
        ))}
      </ul>
      {shown.some((e) => e.c?.about) && <p>{T.calc.about}</p>}
    </div>
  );
}
