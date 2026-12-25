import { ArrowLeft, ArrowRight, Ellipsis, Pencil, Plus, Trash2, Undo2, Users } from "lucide-react";
import { type FocusEvent, Fragment, type MouseEvent as Click, type ReactNode, type RefObject, useEffect, useRef, useState } from "react";
import AddRelationship from "./AddRelationship";
import { type Category, errorMessage, type FieldDef, type Related, type RelationshipType, relationships, relationshipsOfKind } from "./api";
import type { SidesPart } from "./bindings/SidesPart";
import type { RelationshipsOf } from "./bindings/RelationshipsOf";
import { type Editor, LinkedEntry, parse } from "./EntryEditor";
import type { MenuItem } from "./pictures";
import type { RelationshipActions } from "./Relationships";
import { named, show, when } from "./shown";
import { atLeastTwo, byDates, canRemove, doubled, lineData, MOST_SIDES, put, type Row, rowsOf, type Side, sideName, sideOf, sidesIn, taken, toStore } from "./sideRows";
import { T } from "./texts";

/** More in one cell than this are only counted until asked for. */
const MOST = 12;
/** What a right-click on a side's name is told about it. */
export const SIDE = "side:";
/** What the right-click menu can do with a side, and with a relationship that has or could have a place on one. */
export type SidesMenu = { side: (i: number) => MenuItem[]; line: (id: string) => MenuItem[] };

/** What rows of relationships need to know beyond the entry and its editor. */
export type Tied = {
  kinds: RelationshipType[];
  types: Category[];
  /** Changes when something was done elsewhere that may change them. */
  revision: number;
  /** Not a branch. */
  canon: boolean;
  lines: RefObject<RelationshipActions | null>;
  sides: RefObject<SidesMenu | null>;
  /** One was added; `made`: with a new entry. */
  onChanged: (made?: boolean) => void;
  onKind: (id: string, name: string) => void;
  onSay: (words: string, undo?: boolean) => void;
};

/** The relationships of the entry, if one of its fields shows any; null until they are there. */
export function useLines(fields: FieldDef[], timeline: string, entry: string | undefined, ...changes: number[]) {
  const wanted = fields.some((f) => f.kind === "relationships" || f.kind === "sides");
  const of = `${timeline}|${entry}`;
  const [found, setFound] = useState<{ of: string; lines: Related[]; error?: string } | null>(null);
  useEffect(() => {
    if (!wanted || !entry) return;
    let live = true;
    relationships(timeline, entry)
      .then((lines) => live && setFound({ of, lines: lines ?? [] }))
      .catch((err) => live && setFound((f) => ({ of, lines: f?.of === of ? f.lines : [], error: errorMessage(err) })));
    return () => void (live = false);
  }, [wanted, of, ...changes]);
  const here = found?.of === of ? found : null;
  return { lines: here?.lines ?? null, error: here?.error, add: (r: Related) => setFound((f) => ({ of, lines: [...(f?.of === of ? f.lines.filter((l) => l.id !== r.id) : []), r] })) };
}
export type Lines = ReturnType<typeof useLines>;

/** How people are shown: `onOpen` missing, they are only to look at. */
type How = { kinds: RelationshipType[]; canon: boolean; onOpen?: (e: { id: string; name: string }) => void; editing?: boolean; note?: (r: Related) => string[] };

/** Opens the right-click menu of what stands in the same line, for the keyboard and for whoever looks for a button. */
function More({ of }: { of: string }) {
  const open = (e: Click<HTMLButtonElement>) => {
    const at = e.currentTarget.getBoundingClientRect();
    const on = e.currentTarget.parentElement!.querySelector("[data-picture]") ?? e.currentTarget;
    on.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: at.left, clientY: at.bottom + 4 }));
  };
  return (
    <button type="button" className="ghost icon more" aria-haspopup="menu" aria-label={T.sides.moreOf(of)} title={T.sides.more} onClick={open}>
      <Ellipsis size={15} aria-hidden="true" />
    </button>
  );
}

function Person({ r, how, told, children }: { r: Related; how: How; told?: string; children?: ReactNode }) {
  const notes = [[told, r.perhaps && T.asOf.perhaps].filter(Boolean).join(", "), ...(how.note?.(r) ?? [])].filter(Boolean);
  return (
    <li>
      {r.perhaps && <span className="hollow" aria-hidden="true" />}
      <LinkedEntry to={r.other} onOpen={how.onOpen} mark={how.onOpen && { ...lineData(r, how.kinds, how.canon), title: when(r.from, r.to) || undefined }}>
        {notes.length > 0 && <small> {notes.join(" ")}</small>}
      </LinkedEntry>
      {children}
      {how.editing && <More of={named(r.other.name)} />}
    </li>
  );
}

/** A list of people. `dated`: those with the same dates stand under them. `label`: whose list it is, for a screen reader. */
function People({ lines, label, how, dated, told }: { lines: Related[]; label: string; how: How; dated?: boolean; told?: (r: Related) => string }) {
  const [all, setAll] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  // While editing none hides: it may be the one just added.
  const whole = all || how.editing;
  let room = whole ? Infinity : MOST;
  const runs = (dated ? byDates(lines) : [{ when: "", lines }]).map((run) => {
    const here = run.lines.slice(0, room);
    room -= here.length;
    return { ...run, lines: here };
  });
  const more = () => {
    setAll(true);
    // The button goes: on to the first one it stood for.
    requestAnimationFrame(() => box.current?.querySelectorAll<HTMLElement>("li")[MOST]?.querySelector("button")?.focus());
  };
  return (
    <div ref={box} className="people">
      {runs.map((run) =>
        run.lines.length ? (
          <Fragment key={run.when}>
            {run.when && <p className="years">{run.when}</p>}
            <ul aria-label={run.when ? T.sides.during(label, run.when) : label}>
              {run.lines.map((r) => (
                <Person key={r.id} r={r} how={how} told={told?.(r)} />
              ))}
            </ul>
          </Fragment>
        ) : null,
      )}
      {!whole && lines.length > MOST && (
        <button type="button" className="ghost and-more" aria-label={T.sides.andMoreOf(lines.length - MOST, label)} onClick={more}>
          {T.sides.andMore(lines.length - MOST)}
        </button>
      )}
    </div>
  );
}

/** What was focused goes away when someone changes places: the focus stays in the same cell, or at least near. */
function useKeptFocus(root: RefObject<HTMLElement | null>, editing: boolean) {
  const last = useRef<{ el: Element; cell?: string; editing: boolean } | null>(null);
  useEffect(() => {
    const was = last.current;
    if (!was || was.el.isConnected || document.activeElement !== document.body || !root.current) return;
    last.current = null;
    if (was.editing !== editing) return;
    const cell = [...root.current.querySelectorAll<HTMLElement>("[data-cell]")].find((c) => c.dataset.cell === was.cell);
    const first = (at?: HTMLElement | null) => at?.querySelector<HTMLElement>("[data-add]") ?? at?.querySelector<HTMLElement>("button, input");
    (first(cell) ?? first(root.current))?.focus();
  });
  return (e: FocusEvent) => void (last.current = { el: e.target, cell: e.target.closest<HTMLElement>("[data-cell]")?.dataset.cell, editing });
}

/** Adds to a column or a row, where the kind is known: only who is asked. */
function Adder({ from, label, ed, ties, lines, waiting, says, onAdded, onClose }: { from: RelationshipsOf; label: string; ed: Editor; ties: Tied; lines: Related[]; waiting: Related[]; says: (other: string, type: string) => string; onAdded: (r: Related) => void; onClose: () => void }) {
  const [elsewhere, setElsewhere] = useState<string[]>([]);
  useEffect(() => {
    let live = true;
    const both = ties.kinds.find((k) => k.id === from.kind)?.directed === false;
    relationshipsOfKind(ed.timeline, from.kind, 50)
      .then((pairs) => live && setElsewhere((pairs ?? []).flatMap((p) => [...(both || from.inverse ? [p.source.type_name] : []), ...(both || !from.inverse ? [p.target.type_name] : [])])))
      // Only a help for the list: without it every type is offered.
      .catch(() => {});
    return () => void (live = false);
  }, [ed.timeline, from.kind, from.inverse]);
  // A new one is of a type that is there already, or has this kind elsewhere, or of any.
  const here = new Set([...lines.map((r) => r.other.type_name), ...elsewhere]);
  const types = ties.types.filter((t) => here.has(t.name));
  return (
    <div className="side-add">
      <p aria-hidden="true">{label}</p>
      <AddRelationship
        only={{ label, types: (types.length ? types : ties.types).map((t) => t.type_id), there: (other) => waiting.find((r) => r.other.id === other), says, onClose }}
        timeline={ed.timeline}
        entry={ed.draft!}
        types={ties.types}
        kinds={ties.kinds}
        preset={from}
        dropped={null}
        wanted
        example={false}
        reads={(kind, inverse) => kind[inverse ? "inverse_label" : "forward_label"]}
        flush={ed.flush}
        onAdded={onAdded}
        onMade={() => ties.onChanged(true)}
        onEdit={(id) => ties.lines.current?.edit(id)}
        onKind={ties.onKind}
        onSaving={() => {}}
        onSay={ties.onSay}
      />
    </div>
  );
}

const usable = (kinds: RelationshipType[], from: RelationshipsOf | undefined) => kinds.some((k) => k.id === from?.kind && !k.damaged);
const AddButton = ({ label, onClick }: { label: string; onClick: () => void }) => (
  <button type="button" data-add className="ghost side-plus" aria-label={label} onClick={onClick}>
    <Plus size={14} aria-hidden="true" /> {T.sides.add}
  </button>
);

/** The entry's relationships of one kind, as a row. */
export function RelationshipRow({ f, lines, how, ed, ties, add }: { f: FieldDef; lines: Related[]; how: How; ed?: Editor; ties?: Tied; add?: (r: Related) => void }) {
  const [adding, setAdding] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const onFocus = useKeptFocus(root, !!how.editing);
  const people = taken(f.from, lines, how.kinds);
  return (
    <div ref={root} className="tie-row" data-cell="row" onFocus={onFocus}>
      {people.length > 0 && <People lines={people} label={f.label} how={how} told={(r) => when(r.from, r.to)} />}
      {how.editing && ed && ties && (
        !usable(how.kinds, f.from) ? (
          <small className="muted">{T.sides.goneKind}</small>
        ) : adding ? (
          <Adder from={f.from!} label={T.sides.addTo(f.label)} ed={ed} ties={ties} lines={people} waiting={[]} says={(other, type) => (people.some((r) => r.other.id === other) ? T.sides.alreadyHere(type) : type)} onAdded={(r) => (add?.(r), ties.onChanged())} onClose={() => setAdding(false)} />
        ) : (
          <AddButton label={T.sides.addTo(f.label)} onClick={() => setAdding(true)} />
        )
      )}
    </div>
  );
}

type Props = {
  f: FieldDef;
  value: unknown;
  lines: Related[];
  how: How;
  /** With them it can be changed. */
  ed?: Editor;
  ties?: Tied;
  add?: (r: Related) => void;
};
/** Who and what stands on each side of a war, a trial or a match: one column for each, one row for each line of the type. */
export function Sides({ f, value, lines, how, ed, ties, add }: Props) {
  const [adding, setAdding] = useState<{ part: string; side: number } | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const onFocus = useKeptFocus(root, !!how.editing);
  /** The name that gets the focus as soon as its box is there. */
  const want = useRef<number | null>(null);
  useEffect(() => {
    const box = want.current === null ? null : root.current?.querySelectorAll<HTMLElement>("[data-side]")[want.current];
    if (box) (box.focus(), (want.current = null));
  });
  // An answer can come long after it was asked for: it is written into what stands there by then.
  const latest = useRef(ed);
  latest.current = ed;
  const stored = sidesIn(value);
  const editing = !!how.editing && !!ed && !!ties && stored !== null;
  const sides = editing ? atLeastTwo(stored) : (stored ?? []);
  const parts = f.parts ?? [];
  const rows = rowsOf(parts, sides, lines, how.kinds);

  const change = (make: (sides: Side[]) => Side[]) => {
    const now = latest.current!;
    const there = sidesIn(parse(now.draft!.attributes)[f.key]);
    if (there) now.setField(f.key, toStore(atLeastTwo(make(atLeastTwo(there)))));
  };
  const save = (make: (sides: Side[]) => Side[]) => (change(make), void latest.current!.flush());
  const place = (id: string, to: number | null) => save((all) => put(all, id, to));
  const edit = (i: number, patch: Partial<Side>) => change((all) => all.map((s, j) => (j === i ? { ...s, ...patch } : s)));

  const menu = ties?.sides;
  const known = new Set(rows.flatMap((r) => [...r.cells.flat(), ...r.left]).map((r) => r.id));
  useEffect(() => {
    if (!menu) return;
    const icon = { size: 15, "aria-hidden": true } as const;
    menu.current = {
      line: (id) => {
        if (!known.has(id) || !sides.length) return [];
        const at = sideOf(sides, id);
        return [
          ...sides.flatMap((_, i): MenuItem[] => (i === at ? [] : [{ label: at < 0 ? T.sides.putOn(sideName(sides, i)) : T.sides.moveTo(sideName(sides, i)), icon: <Users {...icon} />, run: () => place(id, i) }])),
          ...(at < 0 ? [] : [{ label: T.sides.takeOff, icon: <Undo2 {...icon} />, run: () => place(id, null) }]),
        ];
      },
      side: (i) => {
        if (!sides[i] || !ed) return [];
        const swap = (by: number) => () => save((all) => ((all = [...all]), ([all[i], all[i + by]] = [all[i + by], all[i]]), all));
        const name = sideName(sides, i);
        return [
          { label: T.sides.rename, icon: <Pencil {...icon} />, run: () => ((want.current = i), ed.setEditing(true), editing && root.current?.querySelectorAll<HTMLElement>("[data-side]")[i]?.focus()) },
          { label: T.sides.toLeft, icon: <ArrowLeft {...icon} />, disabled: i === 0, run: swap(-1) },
          { label: T.sides.toRight, icon: <ArrowRight {...icon} />, disabled: i === sides.length - 1, run: swap(1) },
          { label: T.sides.addSide, icon: <Plus {...icon} />, disabled: sides.length >= MOST_SIDES, run: addSide },
          { label: T.sides.remove(name), icon: <Trash2 {...icon} />, disabled: !canRemove(sides, i), run: () => (change((all) => all.filter((_, j) => j !== i)), void ed.flush().then(() => root.current && !latest.current!.unsaved() && ties!.onSay(T.sides.removed(name), true))) },
        ];
      },
    };
    return () => void (menu.current = null);
  });
  const addSide = () => {
    want.current = sides.length;
    ed!.setEditing(true);
    save((all) => (all.length < MOST_SIDES ? [...all, { name: "", of: [], text: {} }] : all));
  };

  if (stored === null)
    return (
      <div className="sides">
        <p>{T.sides.unreadable}</p>
        <p className="as-typed">{show(value)}</p>
        {how.editing && ed && (
          <button type="button" className="ghost" onClick={() => ed.setField(f.key, undefined)}>
            {T.sides.startAgain}
          </button>
        )}
      </div>
    );

  const cols = `side-cols${sides.length > 2 ? " many" : ""}${sides.length === 3 ? " three" : ""}`;
  /** The side's name again, seen where its column doesn't stand under it. */
  const ofSide = (i: number) => <small className="of-side" aria-hidden="true">{sideName(sides, i)}</small>;
  const again = doubled(parts, how.kinds);
  const left = rows.filter((r) => r.left.length);
  /** What is told of someone who is on no side. */
  const waits = (part: SidesPart, r: Related) => [parts.filter((p) => p.from).length > 1 && part.label, when(r.from, r.to)].filter(Boolean).join(", ");
  const row = ({ part, cells, left }: Row) => {
    const all = cells.flat();
    if (!sides.length || (!editing && !(part.from ? all.length : sides.some((s) => s.text[part.id]?.trim())))) return null;
    const dated = part.by_dates && new Set(all.map((r) => when(r.from, r.to))).size > 1;
    const open = editing && adding?.part === part.id && adding.side < sides.length ? adding : null;
    const gone = editing && part.from && (again.has(part.id) ? T.sides.double(again.get(part.id)!) : !usable(how.kinds, part.from) && T.sides.goneKind);
    return (
      <div key={part.id} className="side-row">
        <h4>{part.label}</h4>
        {gone && <small className="muted">{gone}</small>}
        <div className={cols}>
          {cells.map((here, i) => (
            <Fragment key={i}>
              <div className="side-cell" data-cell={`${part.id} ${i}`}>
                {ofSide(i)}
                {part.from ? (
                  <>
                    {here.length > 0 && <People lines={here} label={sideName(sides, i)} how={how} dated={dated} />}
                    {editing && !gone && open?.side !== i && <AddButton label={T.sides.addToSide(part.label, sideName(sides, i))} onClick={() => setAdding({ part: part.id, side: i })} />}
                  </>
                ) : editing ? (
                  <textarea rows={1} aria-label={T.sides.said(part.label, sideName(sides, i))} value={sides[i].text[part.id] ?? ""} onChange={(e) => edit(i, { text: { ...sides[i].text, [part.id]: e.target.value } })} onBlur={() => void ed.flush()} />
                ) : (
                  sides[i].text[part.id]?.trim() && (
                    <p className="as-typed">
                      <span className="sr-only">{T.sides.said(sideName(sides, i), "")}</span>
                      {sides[i].text[part.id]}
                    </p>
                  )
                )}
              </div>
              {open?.side === i && (
                <div className="side-adder" data-cell={`${part.id} ${i}`}>
                  <Adder
                    from={part.from!}
                    label={T.sides.addToSide(part.label, sideName(sides, i))}
                    ed={ed!}
                    ties={ties!}
                    lines={[...all, ...left]}
                    waiting={left}
                    says={(other, type) => (here.some((r) => r.other.id === other) && !left.some((r) => r.other.id === other) ? T.sides.already(type) : type)}
                    onAdded={(r) => {
                      add?.(r);
                      // Gone from the page meanwhile, it waits among those not on a side.
                      if (root.current) place(r.id, i);
                      ties!.onChanged();
                    }}
                    onClose={() => setAdding(null)}
                  />
                </div>
              )}
            </Fragment>
          ))}
        </div>
      </div>
    );
  };
  return (
    <div ref={root} className={`sides${editing ? " editing" : ""}`} onFocus={onFocus}>
      {sides.length > 0 && (
        <div className={`${cols} side-names`} data-cell="names">
          {sides.map((s, i) => (
            <div key={i} data-picture={ed && SIDE + i} data-name={sideName(sides, i)} data-bare>
              {editing ? (
                <>
                  <input data-side aria-label={T.sides.nameOf(i + 1)} placeholder={T.sides.nth(i + 1)} value={s.name} onChange={(e) => edit(i, { name: e.target.value })} onBlur={() => void ed.flush()} />
                  <More of={sideName(sides, i)} />
                </>
              ) : (
                sideName(sides, i)
              )}
            </div>
          ))}
        </div>
      )}
      {editing && sides.length < MOST_SIDES && (
        <button type="button" className="ghost side-plus" onClick={addSide}>
          <Plus size={14} aria-hidden="true" /> {T.sides.addSide}
        </button>
      )}
      {rows.map(row)}
      {left.length > 0 && (
        <div className="unsided" role="group" aria-label={editing ? T.sides.waiting : sides.length ? T.sides.also : T.sides.took} data-cell="left">
          <h4>{editing ? T.sides.waiting : sides.length ? T.sides.also : T.sides.took}</h4>
          {editing ? (
            <ul>
              {left.flatMap(({ part, left }) =>
                left.map((r) => (
                  <Person key={r.id} r={r} how={how} told={waits(part, r)}>
                    <span className="side-pick">
                      {sides.map((_, i) => (
                        <button key={i} type="button" aria-label={T.sides.put(named(r.other.name), sideName(sides, i))} onClick={() => place(r.id, i)}>
                          {sideName(sides, i)}
                        </button>
                      ))}
                    </span>
                  </Person>
                )),
              )}
            </ul>
          ) : (
            left.map(({ part, left }) => <People key={part.id} lines={left} label={part.label} how={how} told={(r) => waits(part, r)} />)
          )}
        </div>
      )}
    </div>
  );
}
