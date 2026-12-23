import { Plus } from "lucide-react";
import { Fragment, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { addRelationship, type Category, createEntry, type Entry, errorMessage, findEntries, getEntry, getType, type LinkTarget, type Related, type RelationshipType, saveRelationshipType } from "./api";
import { nameOf, otherWay } from "./kindWords";
import { bare, blankKind, readyFor } from "./readyKinds";
import { named } from "./shown";
import Terrain from "./Terrain";
import { T } from "./texts";

export type Phrase = { kind: string; inverse: boolean };
/** `own`: a new kind in the author's words, which still needs the other way round. */
type How = { kind: RelationshipType; inverse: boolean; own?: boolean };
/** With `type` and no `id`, an entry still to be made. */
type Who = { id?: string; type?: string; name: string };
type Box = "how" | "who";
type Option = { key: string; words: string; says?: string; head?: string; seal?: string; make?: boolean; pick: () => void };

/** Where the kind is settled for good: only who is asked, one after the other. */
type Only = {
  /** What it is added to, for a screen reader. */
  label: string;
  /** The types a new entry can have, where the kind allows any. */
  types: string[];
  /** One that is there already and is meant instead of a second. */
  there: (other: string) => Related | undefined;
  /** What is told of a match: its type, and if it stands there already. */
  says: (other: string, type: string) => string;
  onClose: () => void;
};

type Props = {
  only?: Only;
  timeline: string;
  entry: Entry;
  types: Category[];
  kinds: RelationshipType[];
  /** "Add another like this": only who is left to choose. */
  preset: Phrase | null;
  /** An entry that was dropped here: only how is left to choose. */
  dropped: { id: string; name: string } | null;
  /** Asked for just now, so it takes the focus. */
  wanted: boolean;
  /** Shows what a line may look like. */
  example: boolean;
  /** How a kind reads from this entry's side. */
  reads: (kind: RelationshipType, inverse: boolean) => string;
  flush: () => Promise<void>;
  onAdded: (added: Related) => void;
  /** An entry or a kind was made on the way. */
  onMade: () => void;
  onEdit: (id: string) => void;
  onKind: (id: string, name: string) => void;
  /** While a line is being saved. */
  onSaving: (on: boolean) => void;
  /** What came of a save when this line is no longer there to show it. */
  onSay: (words: string) => void;
};

/** The phrases chosen last, newest first: a kind's id and which side. */
const RECENT = "sws.phrases";
const recent = () => (localStorage.getItem(RECENT) ?? "").split("|");
const idOf = (h: How) => `${h.kind.id} ${h.inverse}`;
/** More phrases than this are shown in groups. */
const FLAT = 8;
const wordsOf = (text: string) => text.toLowerCase().split(/[\s“”"]+/).filter(Boolean);
const same = (a: string, b: string) => wordsOf(a).join(" ") === wordsOf(b).join(" ");

/** A type and its parent types. */
async function familyOf(type: string) {
  const all = [type];
  // Bounded: an import could make types each other's parent.
  for (let at = type; all.length < 64; ) {
    const parent = (await getType(at))?.parent_type_id;
    if (!parent || all.includes(parent)) break;
    all.push((at = parent));
  }
  return all;
}

/** A relationship being added: a sentence with two blanks, how and who, in either order. */
export default function AddRelationship({ only, timeline, entry, types, kinds, preset, dropped, wanted, example, reads, flush, onAdded, onMade, onEdit, onKind, onSaving, onSay }: Props) {
  const [how, setHow] = useState<How | null>(() => {
    const kind = preset && kinds.find((k) => k.id === preset.kind);
    return kind ? { kind, inverse: preset.inverse } : null;
  });
  const [howText, setHowText] = useState(() => (how ? reads(how.kind, how.inverse) : ""));
  const [who, setWho] = useState<Who | null>(dropped);
  const [whoText, setWhoText] = useState(dropped?.name ?? "");
  /** How an own kind reads the other way. */
  const [back, setBack] = useState("");
  const [bothWays, setBothWays] = useState(false);
  const [open, setOpen] = useState<Box | null>(null);
  /** The option moved to; null until then. */
  const [moved, setHit] = useState<number | null>(null);
  const [family, setFamily] = useState<string[] | null>(null);
  /** The types of the one chosen first; `of`: who that is. */
  const [others, setOthers] = useState<{ of: string; family: string[] } | null>(null);
  /** `of`: the phrase and the words they answer. */
  const [found, setFound] = useState<{ of: string; list: LinkTarget[] }>({ of: "", list: [] });
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState<{ line: Related; kind?: RelationshipType } | null>(null);
  const [saving, setSaving] = useState(false);
  const busy = useRef(false);
  const listId = useId();
  /** Where Enter was pressed, and on what, before the matches for it had come. */
  const enter = useRef<{ at: Box; text: string } | null>(null);
  const box = useRef<HTMLDivElement>(null);
  /** Where the focus goes as soon as it is there; `quiet`: without opening its list. */
  const want = useRef<{ at: Box | "back"; quiet?: boolean } | null>(wanted ? { at: how ? "who" : "how" } : null);
  const quiet = useRef(false);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => void (alive.current = false);
  }, []);
  useLayoutEffect(() => {
    const next = want.current;
    want.current = null;
    if (!next) return;
    const at = box.current?.querySelector<HTMLInputElement>(`[data-box="${next.at}"]`);
    quiet.current = !!next.quiet;
    at?.focus();
    quiet.current = false;
  });

  useEffect(() => {
    let live = true;
    familyOf(entry.type_id).then(
      (all) => live && setFamily(all),
      (err) => live && (setFamily([entry.type_id]), setError(errorMessage(err))),
    );
    return () => void (live = false);
  }, [entry.type_id]);
  const whoKey = who ? `${who.id ?? ""} ${who.type ?? ""}` : "";
  useEffect(() => {
    if (!who) return;
    let live = true;
    (async () => familyOf(who.type ?? (await getEntry(timeline, who.id!))!.type_id))()
      .catch(() => [])
      .then((all) => live && setOthers({ of: whoKey, family: all }));
    return () => void (live = false);
  }, [whoKey, timeline]);

  const known = !!family && (!who || others?.of === whoKey);
  const fits = (allowed: string[], who: string[] | undefined) => !who || !allowed.length || who.some((t) => allowed.includes(t));
  const beyond = ({ kind: k, inverse }: How) => (inverse || !k.directed ? k.allowed_source_types : k.allowed_target_types);
  const offered: How[] = !known
    ? []
    : kinds
        .filter((k) => !k.damaged)
        .flatMap((kind) => [false, ...(kind.directed ? [true] : [])].map((inverse) => ({ kind, inverse })))
        .filter((h) => fits(h.inverse ? h.kind.allowed_target_types : h.kind.allowed_source_types, family!) && fits(beyond(h), who ? others!.family : undefined));
  const typeName = (id: string) => types.find((t) => t.type_id === id)?.name ?? id;
  const typeNames = (ids: string[]) => ids.map(typeName).join(", ");

  const allowed = how ? beyond(how) : [];
  const asked = `${how ? idOf(how) : ""} ${whoText}`;
  useEffect(() => {
    if (who || !whoText.trim()) return;
    let live = true;
    findEntries(timeline, whoText, allowed)
      .catch(() => [])
      .then((list) => {
        if (!live) return;
        setFound({ of: asked, list: list ?? [] });
        setHit(null);
      });
    return () => void (live = false);
  }, [asked, !who, timeline, allowed.join("|")]);
  const fresh = found.of === asked;

  /** Back to a box, unless the author has gone on elsewhere. */
  const refocus = (at: Box) => {
    if (document.activeElement === document.body || box.current?.contains(document.activeElement)) want.current = { at, quiet: true };
  };
  const readsAs = (phrase: string, other: string) => `${named(entry.name)} ${phrase} ${named(other)}`;
  /** Saves, making the kind and the entry first if they are new. What was made is not made twice. */
  const save = async (h: How, w: Who) => {
    if (busy.current) return;
    busy.current = true;
    setSaving(true);
    onSaving(true);
    setError(null);
    setOpen(null);
    let made: RelationshipType | undefined;
    try {
      await flush();
      let other = w.id;
      if (!other) {
        const { id, name, type_id } = await createEntry(w.type!, timeline, w.name);
        other = id;
        setWho({ id, name, type: type_id });
        onMade();
      }
      let kind = h.kind;
      if (!kind.id) {
        kind = made = await saveRelationshipType(kind);
        setHow({ kind, inverse: h.inverse });
        onMade();
      }
      const line = only?.there(other) ?? (await addRelationship(timeline, entry.id, kind.id, h.inverse, other));
      const id = idOf({ kind, inverse: h.inverse });
      localStorage.setItem(RECENT, [id, ...recent().filter((r) => r && r !== id)].slice(0, 12).join("|"));
      if (only) (setWho(null), setWhoText(""));
      else clear();
      setDone({ line, kind: made });
      refocus(only ? "who" : "how");
      onAdded(line);
      if (!alive.current) onSay(T.relationships.added(readsAs(line.phrase, line.other.name)));
    } catch (err) {
      const why = made ? T.relationships.kindMade(made.name, errorMessage(err)) : errorMessage(err);
      setError(why);
      if (!alive.current) onSay(T.relationships.notAdded(readsAs(h.kind[h.inverse ? "inverse_label" : "forward_label"], w.name), why));
      refocus("who");
    } finally {
      busy.current = false;
      setSaving(false);
      onSaving(false);
    }
  };
  const clear = () => {
    setHow(null);
    setHowText("");
    setWho(null);
    setWhoText("");
    forgetBack();
    setError(null);
    setDone(null);
  };
  /** Goes on to what is missing, or saves. */
  const goOn = (h: How | null, w: Who | null) => {
    setOpen(null);
    if (!h) want.current = { at: "how" };
    else if (!w) want.current = { at: "who" };
    else if (!h.own) void save(h, w);
    else if (bothWays || back.trim()) {
      // Two equal wordings have no direction.
      const directed = !bothWays && !same(back, h.kind.forward_label);
      void save({ kind: { ...h.kind, directed, inverse_label: directed ? back.trim() : h.kind.forward_label }, inverse: false, own: true }, w);
    } else {
      want.current = { at: "back" };
      return false;
    }
    return true;
  };
  /** The other way round belongs to one wording. */
  const forgetBack = () => {
    setBack("");
    setBothWays(false);
  };
  const chooseHow = (h: How, words: string) => {
    setHow(h);
    forgetBack();
    setHowText(words);
    setError(null);
    setDone(null);
    goOn(h, who);
  };
  const chooseWho = (w: Who) => {
    setWho(w);
    setWhoText(w.name);
    setError(null);
    goOn(how, w);
  };

  const option = (h: How, more: Partial<Option> = {}): Option => {
    const words = h.kind.id ? reads(h.kind, h.inverse) : h.kind[h.inverse ? "inverse_label" : "forward_label"];
    return { key: h.kind.id ? idOf(h) : words, words, says: typeNames(beyond(h)), pick: () => chooseHow(h, words), ...more };
  };
  /** The phrases for what is typed; `there`: a kind that reads so already but doesn't fit here. */
  const phrases = (): { list: Option[]; there?: How } => {
    if (!known) return { list: [] };
    const last = recent();
    const rank = (h: How) => (last.indexOf(idOf(h)) + 1 || 99) * 1e6 - h.kind.used;
    const sorted = offered.map((h) => ({ h, o: option(h) })).sort((a, b) => rank(a.h) - rank(b.h) || a.o.words.localeCompare(b.o.words));
    const ready = readyFor(kinds).map((g) => g.kinds.flatMap((kind) => [false, ...(kind.directed ? [true] : [])].map((inverse) => option({ kind, inverse }, { says: T.relationships.ready, make: true }))));
    const typed = wordsOf(howText);
    if (!typed.length) {
      if (!sorted.length) return { list: ready.flatMap((g) => g.slice(0, 1)) };
      if (sorted.length <= FLAT) return { list: sorted.map(({ o }) => o) };
      const often = sorted.filter(({ h }) => h.kind.used || last.includes(idOf(h))).slice(0, 5);
      const rest = sorted.filter((x) => !often.includes(x)).map(({ o }) => ({ ...o, says: undefined, head: o.says ? T.relationships.withType(o.says) : T.relationships.withAny }));
      // Whatever is with one type first; with anything last.
      rest.sort((a, b) => Number(a.head === T.relationships.withAny) - Number(b.head === T.relationships.withAny) || a.head.localeCompare(b.head) || a.words.localeCompare(b.words));
      return { list: [...often.map(({ o }) => ({ ...o, head: T.relationships.often })), ...rest] };
    }
    const hits = (all: string) => {
      const words = wordsOf(all);
      return typed.every((t) => words.some((w) => w.startsWith(t)));
    };
    const byKind = (k: RelationshipType) => [k.name, k.forward_label, k.inverse_label, ...Object.values(k.wording.by_field?.words ?? {}).flatMap((w) => [w!.forward, w!.inverse])].join(" ");
    // What reads like it from this side comes before what does from the other; what reads just so, first of all.
    const mine = sorted.filter(({ h, o }) => hits(`${o.words} ${byKind(h.kind)}`)).map(({ o }) => o).sort((a, b) => Number(hits(b.words)) - Number(hits(a.words)));
    const others = ready.flat().filter((o) => hits(o.words)).slice(0, 3);
    const list = [...mine, ...others].sort((a, b) => Number(same(b.words, howText)) - Number(same(a.words, howText)));
    const words = howText.trim().replace(/\s+/g, " ");
    if (list.some((o) => bare(o.words) === bare(words))) return { list };
    const own: Option = { key: "own", words: T.relationships.makeKind(words), make: true, pick: () => chooseHow({ kind: { ...blankKind, forward_label: words, name: nameOf(words) }, inverse: false, own: true }, words) };
    const alike = kinds.flatMap((kind): How[] => (kind.damaged ? [] : [{ kind, inverse: false }, { kind, inverse: true }])).filter(({ kind: k, inverse }) => bare(k[inverse ? "inverse_label" : "forward_label"]) === bare(words));
    // It fits, only in other words for this entry: it is in the list.
    if (alike.some((h) => offered.some((o) => idOf(o) === idOf(h)))) return { list };
    return { list: [...list, own], there: alike[0] };
  };
  const people = (): Option[] =>
    !whoText.trim()
      ? []
      : [
          ...(fresh ? found.list : []).map((t): Option => ({ key: t.id, words: named(t.name), says: only?.says(t.id, t.type_name) ?? t.type_name, seal: t.id, pick: () => chooseWho({ id: t.id, name: named(t.name) }) })),
          // With no list of allowed types, a new one is of the page's own type.
          ...(allowed.length ? allowed : (only?.types ?? [entry.type_id])).map((type): Option => ({ key: `new ${type}`, words: T.relationships.newEntry(typeName(type), whoText.trim()), make: true, pick: () => chooseWho({ type, name: whoText.trim() }) })),
        ];
  const { list: options, there = undefined } = open === "how" && !how ? phrases() : { list: open === "who" && !who ? people() : [] };
  // A second kind that reads like one that is there is only made on purpose, and an entry only of a type that was chosen.
  const hit = moved ?? ((there && options[0].key === "own") || (open === "who" && options[0]?.make && options.length > 1) ? -1 : 0);
  const waiting = open === "how" ? !known : !fresh && !!whoText.trim();
  useEffect(() => {
    const pressed = enter.current;
    if (!pressed || waiting) return;
    enter.current = null;
    if (pressed.at !== open || pressed.text !== (open === "how" ? howText : whoText)) return;
    if (options[0] && !options[0].make) options[0].pick();
  });

  const listing = options.length > 0;
  useEffect(() => {
    // The list opens below the line, which may be the last thing in the window.
    if (listing) box.current?.scrollIntoView?.({ block: "nearest" });
  }, [listing]);
  useEffect(() => void box.current?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: "nearest" }), [hit, listing]);

  const show = (at: Box) => {
    if (saving || quiet.current || open === at) return;
    setOpen(at);
    setHit(null);
  };
  const input = (at: Box) => {
    const [value, chosen] = at === "how" ? [howText, how] : [whoText, who];
    const listed = open === at && options.length > 0;
    return (
      <input
        data-box={at}
        className={`${at === "how" ? "rel-add" : "who"}${chosen ? " chosen" : ""}`}
        role="combobox"
        aria-label={at === "how" ? T.relationships.howRelated : T.relationships.who}
        aria-autocomplete="list"
        aria-expanded={listed}
        aria-controls={listId}
        aria-activedescendant={listed && options[hit] ? `${listId}-${hit}` : undefined}
        aria-describedby={error ? `${listId}-error` : undefined}
        autoComplete="off"
        spellCheck={false}
        placeholder={at === "how" ? T.relationships.how : T.relationships.whom}
        value={value}
        readOnly={saving}
        onFocus={() => show(at)}
        onClick={() => show(at)}
        onBlur={() => (enter.current = null)}
        onChange={(e) => {
          enter.current = null;
          if (at === "how") (setHowText(e.target.value), setHow(null), forgetBack());
          else (setWhoText(e.target.value), setWho(null));
          setOpen(at);
          setHit(null);
          setError(null);
          setDone(null);
        }}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing) return;
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            if (open !== at) return show(at);
            setHit((e.key === "ArrowDown" ? hit + 1 : Math.max(hit, 0) + options.length - 1) % (options.length || 1));
          } else if (e.key === "Enter") {
            e.preventDefault();
            if (chosen) goOn(how, who);
            else if (open !== at) show(at);
            else if (waiting) enter.current = { at, text: value };
            else options[hit]?.pick();
          } else if (e.key === "Tab" && !e.shiftKey && at === "how" && listed && value.trim() && options[hit] && !options[hit].make) {
            // A phrase that is found is taken on the way to who.
            e.preventDefault();
            options[hit].pick();
          }
        }}
      />
    );
  };

  const suggestion = how?.own ? otherWay(how.kind.forward_label) : "";
  const other = who ? who.name : T.relationships.someone;
  return (
    <div
      ref={box}
      role="group"
      aria-label={only?.label ?? T.relationships.add}
      aria-busy={saving}
      className={`sentence adding${how || who || howText || whoText ? " begun" : ""}`}
      onBlur={(e) => {
        if (e.currentTarget.contains(e.relatedTarget)) return;
        setOpen(null);
        // Left empty it has nothing to say any more.
        if (only && !whoText.trim() && !busy.current && document.hasFocus()) only.onClose();
      }}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || saving || !(open || howText || whoText)) return;
        e.stopPropagation();
        if (open && options.length) return setOpen(null);
        if (only) return only.onClose();
        clear();
        want.current = { at: "how", quiet: true };
      }}
    >
      <div className="line">
        {!only && (
          <>
            <span>{named(entry.name)}</span>
            {input("how")}
          </>
        )}
        {input("who")}
      </div>
      {example && !howText && !whoText && !open && <p className="hint">{T.relationships.example(named(entry.name))}</p>}
      <div className={`finder matches${open === "how" ? " phrases" : ""}`} hidden={!options.length}>
        <div id={listId} role="listbox" aria-label={open === "who" ? T.body.matches : T.relationships.howRelated}>
          {options.map((o, i) => (
            <Fragment key={o.key}>
              {o.head && o.head !== options[i - 1]?.head && <div role="presentation" className="head">{o.head}</div>}
              <div
                id={`${listId}-${i}`}
                role="option"
                aria-selected={i === hit}
                className={o.make ? "make" : undefined}
                onMouseDown={(e) => {
                  e.preventDefault();
                  o.pick();
                }}
              >
                {o.seal && (
                  <span className="seal">
                    <Terrain owner={`entry:${o.seal}`} seed={o.seal} zoom={60} round />
                  </span>
                )}
                {o.make && <Plus size={14} aria-hidden="true" />}
                <span className="entry-name">{o.words}</span>
                {o.says && <small>{o.says}</small>}
              </div>
            </Fragment>
          ))}
        </div>
        {open === "who" && allowed.length > 0 && <p>{T.relationships.onlyTypes(typeNames(allowed))}</p>}
        {there && <p role="status">{T.relationships.onlyBetween(howText.trim(), typeNames(beyond({ ...there, inverse: !there.inverse })) || T.kinds.anyType, typeNames(beyond(there)) || T.kinds.anyType)}</p>}
      </div>
      {how?.own && (
        <div className="other-way">
          <small>{T.relationships.otherWay}</small>
          <div className="line">
            <span className={who ? "who" : "word"}>{other}</span>
            {bothWays ? (
              <span>{how.kind.forward_label}</span>
            ) : (
              <Suggested
                data-box="back"
                tab
                label={T.relationships.otherWayName}
                suggestion={suggestion}
                value={back}
                onChange={(v) => (setBack(v), setError(null))}
                onEnter={() => goOn(how, who) || setError(T.relationships.sayOther)}
              />
            )}
            <span>{named(entry.name)}</span>
          </div>
          <label className="same">
            <input type="checkbox" checked={bothWays} onChange={(e) => (setBothWays(e.target.checked), setError(null))} onKeyDown={(e) => e.key === "Enter" && goOn(how, who)} /> {T.relationships.sameBoth}
          </label>
        </div>
      )}
      {error && <p id={`${listId}-error`} ref={reveal} role="alert" className="banner">{error}</p>}
      {how && (how.own || (who && !saving)) && (
        <footer>
          <span className="spacer" />
          <button type="button" className="primary" aria-disabled={saving || !who || (how.own && !bothWays && !back.trim())} onClick={() => goOn(how, who) || setError(T.relationships.sayOther)}>
            {how.own ? T.relationships.makeAndAdd : T.relationships.addIt}
          </button>
        </footer>
      )}
      <div role="status" className={only ? "sr-only" : "added"}>
        {done && (
          <>
            <span>{T.relationships.added(readsAs(done.line.phrase, done.line.other.name))}</span>
            {!only && <button type="button" className="ghost" onClick={() => onEdit(done.line.id)}>{T.relationships.datesDetails}</button>}
            {done.kind && <button type="button" className="ghost" onClick={() => onKind(done.kind!.id, done.kind!.name)}>{T.relationships.moreKind}</button>}
          </>
        )}
      </div>
    </div>
  );
}

/** Below the edge of the window it would be missed. */
const reveal = (e: HTMLElement | null) => void e?.scrollIntoView?.({ block: "nearest" });

type SuggestedProps = {
  /** Tab takes the suggestion too: only where the box must be filled in, as nobody then gets past it by mistake. */
  tab?: boolean;
  label: string; suggestion: string; placeholder?: string; value: string; className?: string; "data-box"?: string; "data-needed"?: boolean; autoFocus?: boolean; onChange: (v: string) => void; onEnter?: () => void };
/** A box with a greyed suggestion while it is empty: the right arrow or its button takes it. */
export function Suggested({ label, suggestion, placeholder, tab, value, onChange, onEnter, ...rest }: SuggestedProps) {
  const at = useRef<HTMLInputElement>(null);
  const offered = !value && !!suggestion;
  return (
    <span className="suggested">
      <input
        {...rest}
        ref={at}
        aria-label={label}
        autoComplete="off"
        placeholder={suggestion || placeholder || T.relationships.how}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (offered && (e.key === "ArrowRight" || (tab && e.key === "Tab" && !e.shiftKey))) (e.preventDefault(), onChange(suggestion));
          else if (e.key === "Enter" && onEnter) (e.preventDefault(), onEnter());
        }}
      />
      {offered && (
        // No stop of its own where Tab in the box does the same.
        <button type="button" tabIndex={tab ? -1 : undefined} aria-label={T.relationships.take(suggestion)} title={T.relationships.take(suggestion)} onClick={() => (onChange(suggestion), at.current?.focus())}>
          {tab ? T.relationships.tabKey : T.relationships.useIt}
        </button>
      )}
    </span>
  );
}
