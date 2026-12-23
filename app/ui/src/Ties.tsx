import { Archive, BookOpen, ChevronDown, CircleHelp, Crosshair, EyeOff, Filter, ImagePlus, List, Maximize, Minus, Network, Pencil, Plus, Waypoints, X, ZoomIn, ZoomOut } from "lucide-react";
import { type MouseEvent as Press, type ReactNode, type Ref, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { type CanonStatus, type Category, changes, errorMessage, type Graph, type GraphEdge, type GraphNode, neighbourhood, type RelationshipType, setPicture } from "./api";
import { drawGraph, HIGH_CONTRAST, type Ink, LINES, readInk, SHAPES } from "./drawGraph";
import { square } from "./drawing";
import { chain, finders, fit, hit, layout, routes, toScreen, type View } from "./graphLayout";
import { loadPictures, type MenuItem, usePicture, usePictures } from "./pictures";
import { SAVED_VIEW } from "./SavedViews";
import { named, when } from "./shown";
import { useTheme } from "./theme";
import { T } from "./texts";

/** How ties are shown: kept while the author goes from one entry to another. `off`: the kinds that aren't followed. */
export type TiesView = { steps: number; off: string[]; archived: boolean; unsure: boolean; list: boolean };
export const FIRST_VIEW: TiesView = { steps: 2, off: [], archived: false, unsure: true, list: false };
/** What the right-click menus and the list of commands offer here. */
export type TiesActions = { chart: () => MenuItem[]; kind: (id: string, name: string) => MenuItem[]; tie: (id: string) => MenuItem[][] };
/** Marks a tie's own menu, as `entry:` does an entry's. */
export const TIE = "tie:";

type Props = {
  timeline: string;
  timelineName: string;
  centre: { id: string; name: string };
  kinds: RelationshipType[];
  /** Null while they are read. */
  types: Category[] | null;
  statuses: CanonStatus[];
  view: TiesView;
  onView: (change: (v: TiesView) => TiesView) => void;
  /** The saved view in use, if any, and the way to save this one. */
  saved: { label: string; saveThis: MenuItem };
  /** What is still being typed on another page is saved before the ties are read. */
  save: () => Promise<void>;
  actions: Ref<TiesActions>;
  onOpen: (e: { id: string; name: string }) => void;
  onCentre: (e: { id: string; name: string }) => void;
  /** Each entry that is read, for the menus of the tabs. */
  onRead: (id: string, archived: boolean) => void;
  onEditTie: (tie: string, on: { id: string; name: string }) => void;
};
type Chosen = { node: string } | { edge: string } | null;
/** Within it, Windows takes a second press for a double click unless the author chose otherwise. */
const DOUBLE_CLICK = 500;
const icon = { size: 15, "aria-hidden": true } as const;
/** The largest a picture gets on the chart, in pixels of the page: the centre's, zoomed in. */
const PICTURE = 80;
/** Set aside for the names of the outermost entries. */
const MARGIN = { left: 70, right: 70, top: 34, bottom: 44 };

/** Who and what is tied to an entry, and how (#22): a chart, or the same as a list. */
export default function Ties({ timeline, timelineName, centre, kinds, types, statuses, view, onView, saved, save, actions, onOpen, onCentre, onRead, onEditTie }: Props) {
  const [answer, setAnswer] = useState<{ at: string; steps: number; graph: Graph } | null>(null);
  const [problem, setProblem] = useState<{ at: string; text: string; gone: boolean } | null>(null);
  const [choice, setChoice] = useState<{ at: string; what: Chosen; held?: boolean }>({ at: "", what: null });
  const here = `${timeline}|${centre.id}`;
  // Any write may change what is drawn: a relationship, a name, a kind, the archive.
  const written = useSyncExternalStore(changes.subscribe, changes.done);
  const off = view.off.filter((id) => kinds.some((k) => k.id === id));
  const follow = off.length ? kinds.map((k) => k.id).filter((id) => !off.includes(id)) : null;
  const arrived = useRef("");
  useEffect(() => {
    let live = true;
    // Only on arriving: a save that fails is a write too, and would come back here for ever.
    const first = arrived.current !== here;
    arrived.current = here;
    (first ? save() : Promise.resolve())
      .then(() => neighbourhood(timeline, { centre: centre.id, depth: view.steps, kinds: follow, archived: view.archived, unsure: view.unsure }))
      .then((graph) => {
        if (!live || !graph) return;
        setAnswer({ at: here, steps: view.steps, graph });
        graph.nodes.forEach((n) => onRead(n.id, n.archived));
        setProblem(null);
      })
      .catch((err) => live && setProblem({ at: here, text: errorMessage(err), gone: (err as { kind?: string } | null)?.kind === "NotFound" }));
    return () => {
      live = false;
    };
  }, [here, view.steps, follow?.join("|"), view.archived, view.unsure, written]);

  const failed = problem?.at === here ? problem : null;
  // The ties of another entry or timeline are never shown under this one's name.
  const graph = answer?.at === here && !failed?.gone ? answer.graph : null;
  const chosen = useMemo((): Chosen => {
    const { at, what } = choice;
    if (at !== here || !graph || !what) return null;
    return ("node" in what ? graph.nodes.some((n) => n.id === what.node) : graph.edges.some((e) => e.id === what.edge)) ? what : null;
  }, [choice, here, graph]);
  /** `held`: by a press that may be the first of two, so nothing moves and the card takes no presses for a moment. */
  const choose = (what: Chosen, held = false) => setChoice({ at: here, what, held });
  useEffect(() => {
    if (!choice.held) return;
    const timer = setTimeout(() => setChoice((c) => ({ ...c, held: false })), DOUBLE_CLICK);
    return () => clearTimeout(timer);
  }, [choice]);

  const nodes = useMemo(() => new Map(graph?.nodes.map((n) => [n.id, n])), [graph]);
  const nameOf = (id: string) => named(nodes.get(id)?.name ?? "");
  const kindName = (id: string) => named(kinds.find((k) => k.id === id)?.name ?? "");
  /** A tie as it reads from the page of `from`. */
  const reads = (e: GraphEdge, from: string) => {
    const back = e.source !== from;
    return T.ties.reads(back ? e.inverse_phrase : e.phrase, nameOf(back ? e.source : e.target), when(e.from, e.to));
  };
  const doubts = (e: GraphEdge) =>
    [
      !e.fact && (statuses.find((s) => s.key === e.canon_status)?.label ?? e.canon_status),
      e.claimed_by !== null && T.ties.claimed(named(e.claimed_by)),
    ].filter(Boolean) as string[];
  const title = named(graph?.nodes[0].name ?? centre.name);
  const whereIs = (n: GraphNode) => (n.step ? T.ties.away(n.type_name, n.step, title) : T.ties.centre(n.type_name));

  const change = (part: Partial<TiesView>) => onView((v) => ({ ...v, ...part }));
  const chart = useRef<ChartActions>(null);
  const kindItems = (id: string, name: string): MenuItem[] => [
    { label: T.ties.onlyKind(name), icon: <Filter {...icon} />, run: () => change({ off: kinds.map((k) => k.id).filter((k) => k !== id) }) },
    { label: T.ties.hideKind(name), icon: <EyeOff {...icon} />, run: () => change({ off: [...off.filter((k) => k !== id), id] }) },
  ];
  useImperativeHandle(actions, () => ({
    kind: kindItems,
    chart: () => [
      ...(view.list
        ? [{ label: T.ties.asChart, icon: <Network {...icon} />, run: () => change({ list: false }) }]
        : [
            { label: T.ties.fit, keys: "0", icon: <Maximize {...icon} />, run: () => chart.current?.fit() },
            { label: T.ties.zoomIn, keys: "+", icon: <ZoomIn {...icon} />, run: () => chart.current?.zoom(1.3) },
            { label: T.ties.zoomOut, keys: "−", icon: <ZoomOut {...icon} />, run: () => chart.current?.zoom(1 / 1.3) },
            { label: T.ties.asList, icon: <List {...icon} />, run: () => change({ list: true }) },
          ]),
      ...(view.steps < 4 ? [{ label: T.ties.farther, icon: <Plus {...icon} />, run: () => change({ steps: view.steps + 1 }) }] : []),
      ...(view.steps > 1 ? [{ label: T.ties.nearer, icon: <Minus {...icon} />, run: () => change({ steps: view.steps - 1 }) }] : []),
      { label: view.unsure ? T.ties.hideUnsure : T.ties.showUnsure, icon: <CircleHelp {...icon} />, run: () => change({ unsure: !view.unsure }) },
      { label: view.archived ? T.ties.hideArchived : T.ties.showArchived, icon: <Archive {...icon} />, run: () => change({ archived: !view.archived }) },
      ...(off.length ? [{ label: T.ties.allKinds, icon: <Waypoints {...icon} />, run: () => change({ off: [] }) }] : []),
      saved.saveThis,
    ],
    tie: (id) => {
      const e = graph?.edges.find((x) => x.id === id);
      if (!e) return [];
      const ends = [...new Set([e.source, e.target])].map((end) => nodes.get(end)!);
      const editable = ends.find((n) => !n.archived);
      const kind = kinds.find((k) => k.id === e.kind);
      return [
        [
          ...ends.filter((n) => n.id !== centre.id).map((n) => ({ label: T.ties.makeCentreNamed(named(n.name)), icon: <Crosshair {...icon} />, run: () => onCentre(n) })),
          ...ends.map((n) => ({ label: T.workspace.openNamed(named(n.name)), icon: <BookOpen {...icon} />, run: () => onOpen(n) })),
          ...(editable && !kind?.damaged ? [{ label: T.relationships.editThis, icon: <Pencil {...icon} />, run: () => onEditTie(id, editable) }] : []),
        ],
        kindItems(e.kind, kindName(e.kind)),
      ];
    },
  }));

  // By all the types there are, the oldest first: a mark stays the same on every chart, and when a type is added.
  const known = useRef<string[]>([]);
  if (types) known.current = types.map((t) => t.type_id).sort();
  const shapeOf = (type: string) => Math.max(0, known.current.indexOf(type)) % SHAPES.length;
  const shown = useMemo(() => [...new Map(graph?.nodes.map((n) => [n.type_id, n.type_name]))].sort((a, b) => a[1].localeCompare(b[1]) || (a[0] < b[0] ? -1 : 1)), [graph]);
  const lineOf = (kind: string) => Math.max(0, kinds.findIndex((k) => k.id === kind)) % LINES.length;
  const counts = useMemo(() => {
    const all = new Map<string, number>();
    for (const e of graph?.edges ?? []) all.set(e.kind, (all.get(e.kind) ?? 0) + 1);
    return all;
  }, [graph]);

  const node = chosen && "node" in chosen ? nodes.get(chosen.node)! : null;
  const edge = chosen && "edge" in chosen ? graph!.edges.find((e) => e.id === chosen.edge)! : null;
  const way = useMemo(() => (graph && node ? chain(graph, node.id) : []), [graph, node]);
  /** From the centre to the chosen entry, one sentence for each step. */
  const sentences = way.slice(1).map((s, i) => ({ from: way[i].node, tie: s.edge!, text: reads(s.edge!, way[i].node.id), doubts: doubts(s.edge!) }));
  const wholeTie = (e: GraphEdge) => `${nameOf(e.source)} ${reads(e, e.source)}`;
  const words = { reads, doubts, kindName, wholeTie };
  const drawn = node ? graph!.edges.filter((e) => e.source === node.id || e.target === node.id).length : 0;
  const said = edge
    ? [wholeTie(edge), ...doubts(edge)].join(", ")
    : node
      ? T.ties.said(named(node.name), whereIs(node), sentences.map((s) => [`${named(s.from.name)} ${s.text}`, ...s.doubts].join(", ")).join("; "))
      : "";

  const others = (graph?.nodes.length ?? 1) - 1;
  const toggle = (id: string) => change({ off: off.includes(id) ? off.filter((k) => k !== id) : [...off, id] });
  const key = (
    <KeyPanel list={view.list} onFold={() => chart.current?.redraw()}>
      <ul>
        {kinds.map((k) => (
          <li key={k.id}>
            <label>
              <input type="checkbox" checked={!off.includes(k.id)} onChange={() => toggle(k.id)} />
              <Sample {...LINES[lineOf(k.id)]} />
              <span className="grow">{named(k.name)}</span> {!off.includes(k.id) && <small>{counts.get(k.id) ?? 0}</small>}
            </label>
          </li>
        ))}
      </ul>
      <h3>{T.ties.also}</h3>
      <ul>
        <li>
          <label>
            <input type="checkbox" checked={view.unsure} onChange={() => change({ unsure: !view.unsure })} />
            <Sample dash={[6, 5]} width={2} />
            <span className="grow">
              {T.ties.unsure} <small>{T.ties.unsureWhy}</small>
            </span>
          </label>
        </li>
        <li>
          <label>
            <input type="checkbox" checked={view.archived} onChange={() => change({ archived: !view.archived })} />
            <Mark shape={0} hollow />
            <span className="grow">{T.ties.archived}</span>
          </label>
        </li>
      </ul>
      {!view.list && shown.length > 1 && (
        <>
          <h3>{T.ties.marks}</h3>
          <ul className="ties-marks">
            {shown.map(([id, name]) => (
              <li key={id}>
                <Mark shape={shapeOf(id)} /> {name}
              </li>
            ))}
          </ul>
        </>
      )}
    </KeyPanel>
  );
  const card = chosen && !view.list && (
    <aside className={`ties-card${choice.held ? " held" : ""}`} aria-label={T.ties.chosen}>
      <button type="button" className="ghost icon" aria-label={T.ties.unchoose} title={T.ties.unchoose} onClick={() => (choose(null), chart.current?.focus())}>
        <X {...icon} />
      </button>
      {node && (
        <>
          <small>{whereIs(node)}</small>
          <h2>{named(node.name)}</h2>
          {when(node.from, node.to) && <p>{when(node.from, node.to)}</p>}
          {node.archived && <p className="muted">{T.relationships.archived}</p>}
          {sentences.length > 0 && (
            <>
              <h3>{T.ties.how}</h3>
              <ol className="ties-way">
                {sentences.map((s) => (
                  <li key={s.from.id}>
                    {named(s.from.name)} <small><TieButton tie={s.tie} words={words}>{s.text}</TieButton></small>
                    {s.doubts.map((d) => <small key={d} className="tag">{d}</small>)}
                  </li>
                ))}
                <li>{named(node.name)}</li>
              </ol>
            </>
          )}
          <p className="muted">
            {T.ties.drawn(drawn)}
            {node.more > 0 && <b>{T.ties.more(node.more)}</b>}
          </p>
          <div className="row">
            {node.step > 0 && <button type="button" className="primary" onClick={() => (chart.current?.focus(), onCentre(node))}>{T.ties.makeCentre}</button>}
            <button type="button" onClick={() => onOpen(node)}>{T.common.open}</button>
            <PictureButton owner={`entry:${node.id}`} onError={(text) => setProblem(text === null ? null : { at: here, text, gone: false })} />
          </div>
        </>
      )}
      {edge && (
        <>
          <small>{kindName(edge.kind)}</small>
          <h2>{wholeTie(edge)}</h2>
          {doubts(edge).map((d) => <p key={d} className="muted">{d}</p>)}
          <div className="row">
            {[...new Set([edge.source, edge.target])].map((id) => (
              <button key={id} type="button" onClick={() => onOpen(nodes.get(id)!)}>{T.workspace.openNamed(nameOf(id))}</button>
            ))}
            <TieButton tie={edge} words={words} className="">{T.ties.actions}</TieButton>
          </div>
        </>
      )}
    </aside>
  );

  return (
    <div className={`ties${view.list ? " as-list" : ""}`}>
      <header className="ties-head">
        <div className="title-block">
          <h1 className="title">{T.ties.of(title)}</h1>
          <p className="subtitle" aria-live="polite">
            {graph && !failed && (graph.cut ? T.ties.cut(others, view.steps) : T.ties.reach(graph.nodes[0].type_name, others, view.steps, timelineName))}
            {graph && !failed && graph.cut_ties && ` ${T.ties.cutTies}`}
            {graph && !failed && others === 0 && !graph.edges.length && ` ${graph.hidden ? T.ties.hidden(graph.hidden) : off.length || !view.unsure ? T.ties.nothingTicked : T.ties.nothing}`}
          </p>
          {graph && !failed && others === 0 && graph.hidden > 0 && (
            <button type="button" onClick={() => (chart.current?.focus(), change({ archived: true }))}>{T.ties.showArchived}</button>
          )}
        </div>
        <span className="ties-bar">
          <span className="switch" role="group" aria-label={T.ties.stepsName}>
            <span aria-hidden="true">{T.ties.stepsName}</span>
            {[1, 2, 3, 4].map((n) => (
              <button key={n} type="button" aria-label={T.ties.steps(n)} aria-pressed={view.steps === n} onClick={() => change({ steps: n })}>
                {n}
              </button>
            ))}
          </span>
          <button type="button" className="ghost" data-picture={SAVED_VIEW} data-name={T.savedViews.heading} data-bare aria-haspopup="menu" aria-label={T.savedViews.button(saved.label)} onClick={openMenu}>
            <span className="view-in-use">{saved.label || T.savedViews.heading}</span> <ChevronDown {...icon} />
          </button>
          <span className="switch" role="group" aria-label={T.ties.view}>
            <button type="button" aria-pressed={!view.list} onClick={() => change({ list: false })}>{T.ties.viewChart}</button>
            <button type="button" aria-pressed={view.list} onClick={() => change({ list: true })}>{T.ties.viewList}</button>
          </span>
        </span>
      </header>
      {failed && (failed.gone ? <p className="empty">{T.workspace.notHere(named(centre.name))}</p> : <p role="alert" className="banner">{failed.text}</p>)}
      <p aria-live="polite" className="sr-only">{view.list ? "" : said}</p>
      {!failed?.gone &&
        (view.list ? (
          <div className="ties-body">
            {key}
            {graph && <TiesList graph={graph} centre={title} chosen={node?.id} words={words} onOpen={onOpen} onCentre={onCentre} />}
          </div>
        ) : (
          <Chart
            graph={graph}
            place={here}
            fitted={`${here}|${answer?.steps}`}
            held={!!choice.held}
            name={title}
            chosen={chosen}
            onChoose={choose}
            onCentre={onCentre}
            actions={chart}
            looks={{ lineOf, shapeOf, directed: (id) => kinds.find((k) => k.id === id)?.directed ?? true }}
            words={words}
          >
            {key}
            {card}
          </Chart>
        ))}
    </div>
  );
}

function Sample({ dash, width, double }: { dash: number[]; width: number; double?: boolean }) {
  return (
    <svg width="34" height="12" aria-hidden="true" stroke="currentColor" strokeLinecap="round" strokeWidth={double ? 1.8 : width} strokeDasharray={dash.join(" ")}>
      <path d={double ? "M2 4H32M2 8H32" : "M2 6H32"} />
    </svg>
  );
}
function Mark({ shape, hollow }: { shape: number; hollow?: boolean }) {
  return (
    <svg className={hollow ? "mark hollow" : "mark"} width="16" height="16" viewBox="-1.5 -1.5 3 3" aria-hidden="true">
      {shape ? <polygon points={SHAPES[shape].map((p) => `${p.x},${p.y}`).join(" ")} /> : <circle r="1" />}
    </svg>
  );
}

/** Open where there is room for it beside the chart. */
function KeyPanel({ list, onFold, children }: { list: boolean; onFold: () => void; children: ReactNode }) {
  const box = useRef<HTMLDetailsElement>(null);
  useEffect(() => {
    const small = window.matchMedia?.("(max-width: 899px), (max-height: 599px)");
    if (!small) return;
    // Also when the window is made smaller or larger; in between the author opens and folds it.
    const follow = () => box.current && (box.current.open = !small.matches);
    follow();
    small.addEventListener("change", follow);
    return () => small.removeEventListener("change", follow);
  }, [list]);
  return (
    <details ref={box} className="ties-key" open onToggle={onFold}>
      <summary><h2>{T.ties.key}</h2></summary>
      {children}
    </details>
  );
}

type Words = { reads: (e: GraphEdge, from: string) => string; doubts: (e: GraphEdge) => string[]; kindName: (id: string) => string; wholeTie: (e: GraphEdge) => string };
/** What the menu needs to know of a tie, as attributes. */
const tieData = (e: GraphEdge, words: Words): Record<string, string> => ({ picture: TIE + e.id, name: words.wholeTie(e), bare: "true", kind: e.kind, kindName: words.kindName(e.kind) });
const attributes = (of: Record<string, string>) => Object.fromEntries(Object.entries(of).map(([k, v]) => [`data-${k.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)}`, v]));
/** Opens the right-click menu of the button that was pressed, below it. */
const openMenu = (e: Press<HTMLButtonElement>) => {
  const at = e.currentTarget.getBoundingClientRect();
  e.currentTarget.focus(); // WebKit doesn't by itself
  e.currentTarget.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: at.left, clientY: at.bottom }));
};
/** A tie in words: a press opens its right-click menu, as the menu key does. */
function TieButton({ tie, words, className = "ties-tie", children }: { tie: GraphEdge; words: Words; className?: string; children: ReactNode }) {
  return (
    <button
      type="button"
      className={className}
      aria-haspopup="menu"
      {...attributes(tieData(tie, words))}
      onClick={openMenu}
    >
      {children}
    </button>
  );
}
/** The same ties as text, for reading, the keyboard and screen readers: every tie stands at the later of its two entries. */
function TiesList({ graph, centre, chosen, words, onOpen, onCentre }: { graph: Graph; centre: string; chosen?: string; words: Words } & Pick<Props, "onOpen" | "onCentre">) {
  const finder = finders(graph);
  const order = new Map(graph.nodes.map((n, i) => [n.id, i]));
  const found = new Set(graph.nodes.map((n) => n.via));
  const extra = new Map<string, GraphEdge[]>();
  for (const e of graph.edges) {
    if (found.has(e.id)) continue;
    const later = order.get(e.source)! > order.get(e.target)! ? e.source : e.target;
    extra.set(later, [...(extra.get(later) ?? []), e]);
  }
  const line = (n: GraphNode, e: GraphEdge) => (
    <span key={e.id}>
      <TieButton tie={e} words={words}>{words.reads(e, n.id)}</TieButton> {words.doubts(e).map((d) => <small key={d} className="tag">{d}</small>)}
    </span>
  );
  const steps = [...new Set(graph.nodes.map((n) => n.step))];
  return (
    <div className="ties-list">
      {steps.map((step) => (
        <section key={step}>
          {step > 0 && <h2>{T.ties.from(step, centre)}</h2>}
          <ul>
            {graph.nodes.filter((n) => n.step === step).map((n) => {
              const via = finder.get(n.id)?.edge;
              const name = named(n.name);
              return (
                <li
                  key={n.id}
                  className={`${n.id === chosen ? "on" : ""}${n.archived ? " archived" : ""}`}
                  data-picture={`entry:${n.id}`}
                  data-name={n.name}
                  data-ties
                  data-archived={n.archived || undefined}
                  data-kind={via?.kind}
                  data-kind-name={via && words.kindName(via.kind)}
                >
                  {n.step ? <button type="button" className="entry-name" title={T.ties.makeCentreNamed(name)} onClick={() => onCentre(n)}>{name}</button> : <b className="entry-name">{name}</b>}
                  <span className="ties-reads">
                    {via && line(n, via)}
                    {extra.get(n.id)?.map((e) => line(n, e))}
                    {n.more > 0 && <small>{T.ties.moreTies(n.more)}</small>}
                  </span>
                  <small>
                    {n.step ? n.type_name : T.ties.centre(n.type_name)}
                    {when(n.from, n.to) && ` · ${when(n.from, n.to)}`}
                    {n.archived && ` · ${T.relationships.archived}`}
                  </small>
                  <button type="button" className="ghost icon" aria-label={T.workspace.openNamed(name)} title={T.workspace.openNamed(name)} onClick={() => onOpen(n)}>
                    <BookOpen {...icon} />
                  </button>
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </div>
  );
}

/** Chooses the entry's picture, which its page, its card and the chart show. */
function PictureButton({ owner, onError }: { owner: string; onError: (text: string | null) => void }) {
  const file = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const has = usePicture(owner);
  return (
    <>
      <button type="button" disabled={busy} onClick={() => file.current!.click()}>
        <ImagePlus {...icon} /> {has ? T.pictures.change : T.pictures.choose}
      </button>
      <input
        ref={file}
        type="file"
        hidden
        accept="image/png,image/jpeg,image/webp,image/gif"
        onChange={(e) => {
          const picked = e.target.files?.[0];
          e.target.value = "";
          if (!picked) return;
          onError(null);
          setBusy(true);
          setPicture(owner, picked)
            .then(loadPictures)
            .catch((err) => onError(errorMessage(err)))
            .finally(() => setBusy(false));
        }}
      />
    </>
  );
}

type ChartActions = { fit: () => void; redraw: () => void; zoom: (by: number) => void; focus: () => void };
type Looks = { lineOf: (kind: string) => number; shapeOf: (type: string) => number; directed: (kind: string) => boolean };
/** The canvas. What is chosen has a button of its own over it, which holds the focus and says what the keyboard is on. */
function Chart({ graph, place, fitted, held, name, chosen, onChoose, onCentre, actions, looks, words, children }: {
  graph: Graph | null;
  place: string;
  /** When it changes, all of the chart is shown again. */
  fitted: string;
  /** Nothing moves yet: this press may be the first of two. */
  held: boolean;
  name: string;
  chosen: Chosen;
  onChoose: (what: Chosen, held?: boolean) => void;
  onCentre: Props["onCentre"];
  actions: Ref<ChartActions>;
  looks: Looks;
  words: Words;
  children: ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const at = useRef<HTMLButtonElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  const [theme] = useTheme();
  const [ink, setInk] = useState<Ink | null>(null);
  useEffect(() => {
    const read = () => setInk(readInk());
    read();
    // The names are measured, so they wait for their letters.
    void document.fonts?.ready.then(read);
    const contrast = window.matchMedia?.(HIGH_CONTRAST);
    contrast?.addEventListener("change", read);
    return () => contrast?.removeEventListener("change", read);
  }, [theme]);

  useLayoutEffect(() => {
    const measure = () => setSize({ w: box.current?.clientWidth ?? 0, h: box.current?.clientHeight ?? 0 });
    measure();
    window.addEventListener("resize", measure); // also when the window goes to a screen with other pixels
    const watch = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    watch?.observe(box.current!);
    return () => {
      window.removeEventListener("resize", measure);
      watch?.disconnect();
    };
  }, []);
  const stretch = Math.round(Math.max(1, Math.min(1.6, size.w / (size.h || 1))) * 10) / 10;
  const plan = useMemo(() => {
    if (!graph) return null;
    const places = layout(graph, stretch);
    return { graph, layout: places, routes: routes(graph, places) };
  }, [graph, stretch]);

  const chosenPictures = usePictures();
  /** By entry, as large as the centre's can get. */
  const [pictures, setPictures] = useState(new Map<string, HTMLCanvasElement>());
  const side = Math.ceil(PICTURE * (window.devicePixelRatio || 1));
  const wanted = graph?.nodes.flatMap((n) => chosenPictures[`entry:${n.id}`] ? [`${n.id} ${chosenPictures[`entry:${n.id}`]}`] : []).join("|") ?? "";
  useEffect(() => {
    let live = true;
    const all = wanted ? wanted.split("|").map((x) => x.split(" ")) : [];
    // One that was changed or taken away goes at once; the others stay while they are read.
    setPictures((old) => new Map([...old].filter(([id, c]) => all.some(([i, sha]) => i === id && c.dataset.sha === sha))));
    for (const [id, sha] of all)
      square(sha, side, () => live).then(
        (from) => {
          if (!live || !from) return;
          // The same picture may be another entry's too, or drawn elsewhere, so what it is of is kept on the side.
          from.dataset.sha = sha;
          setPictures((old) => new Map(old).set(id, from));
        },
        () => {}, // A damaged one: the mark stays, and the entry's page tells.
      );
    return () => {
      live = false;
    };
  }, [wanted, side]);

  /** Where the chart was moved to, by the author or aside for what is chosen (`aside`); null shows all of it. */
  const moved = useRef<(View & { aside?: boolean }) | null>(null);
  const shownAt = useRef("");
  if (shownAt.current !== place + fitted) [shownAt.current, moved.current] = [place + fitted, null];
  const hover = useRef<string | null>(null);
  const rect = (selector: string) => {
    const [outer, inner] = [box.current!.getBoundingClientRect(), box.current!.querySelector(selector)?.getBoundingClientRect()];
    return inner && { left: inner.left - outer.left, top: inner.top - outer.top, right: inner.right - outer.left, bottom: inner.bottom - outer.top };
  };
  const seen = (): View => {
    if (moved.current) return moved.current;
    const key = rect(".ties-key[open]");
    // Beside the key while there is room for both.
    const left = key && size.w >= 820 ? key.right : 0;
    const side = Math.min(MARGIN.left, size.w * 0.12);
    return fit(plan!.layout, size, { ...MARGIN, left: left + side, right: side });
  };
  const nodeId = chosen && "node" in chosen ? chosen.node : null;
  const edgeId = chosen && "edge" in chosen ? chosen.edge : null;
  const focused = graph?.nodes.find((n) => n.id === nodeId) ?? graph?.nodes[0];
  const way = useMemo(() => new Set(graph && nodeId ? chain(graph, nodeId).flatMap((s) => [s.node.id, ...(s.edge ? [s.edge.id] : [])]) : []), [graph, nodeId]);

  const draw = () => {
    if (!plan || !focused || !size.w || !size.h) {
      if (canvas.current) canvas.current.width = 0; // nothing of another entry's stays
      return;
    }
    const view = seen();
    const p = toScreen(view, plan.layout.places.get(focused.id)!);
    if (at.current) at.current.style.translate = `${Math.max(0, Math.min(size.w, p.x))}px ${Math.max(0, Math.min(size.h, p.y))}px`;
    const pen = ink && canvas.current?.getContext("2d");
    if (!pen) return;
    const ratio = window.devicePixelRatio || 1;
    const [w, h] = [Math.round(size.w * ratio), Math.round(size.h * ratio)];
    if (canvas.current!.width !== w || canvas.current!.height !== h) [canvas.current!.width, canvas.current!.height] = [w, h];
    const covered = [".ties-key", ".ties-card", ".ties-zoom"].flatMap((s) => {
      const r = rect(s);
      return r ? [{ x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }] : [];
    });
    pen.setTransform(ratio, 0, 0, ratio, 0, 0);
    drawGraph(pen, { ...plan, view, size, ...looks, chosen: nodeId ?? edgeId, way, hover: hover.current, covered, pictures }, ink);
  };
  const drawRef = useRef(draw);
  drawRef.current = draw;
  const waiting = useRef(0);
  const redraw = () => {
    cancelAnimationFrame(waiting.current);
    waiting.current = requestAnimationFrame(() => drawRef.current());
  };
  useEffect(() => () => cancelAnimationFrame(waiting.current), []);
  /** Moves what is chosen out from under the key and the card, and into the window. */
  const makeRoom = () => {
    if (!plan || !nodeId || !size.w) return;
    const view = seen();
    const p = toScreen(view, plan.layout.places.get(nodeId)!);
    let { x, y } = p;
    for (const under of [rect(".ties-key[open]"), rect(".ties-card")]) {
      if (!under || x < under.left - 40 || x > under.right + 40 || y < under.top - 50 || y > under.bottom) continue;
      // The shorter way, so that the rest stays where it was as far as it can.
      const aside = under.left < size.w - under.right ? under.right + 90 : under.left - 90;
      const above = under.top - 60;
      if (aside > 40 && aside < size.w - 40 && (above < 30 || Math.abs(aside - x) < y - above)) x = aside;
      else y = above;
    }
    x = Math.max(40, Math.min(size.w - 40, x));
    y = Math.max(30, Math.min(size.h - 50, y));
    if (x === p.x && y === p.y) return;
    moved.current = { k: view.k, x: view.x + x - p.x, y: view.y + y - p.y, aside: !moved.current || moved.current.aside };
  };
  const roomFor = useRef<string | null>(null);
  useLayoutEffect(() => {
    if (held) return;
    // The same one on a chart read again or of another size: where the author moved it to, it stays.
    if (roomFor.current === nodeId) {
      if (moved.current && !moved.current.aside) return;
      moved.current = null;
    }
    roomFor.current = nodeId;
    makeRoom();
  }, [nodeId, held, plan, size]);
  useLayoutEffect(() => drawRef.current());

  const zoom = (by: number, x = size.w / 2, y = size.h / 2) => {
    if (!plan) return;
    const view = seen();
    const k = Math.max(0.12, Math.min(4, view.k * by));
    moved.current = { k, x: x - ((x - view.x) * k) / view.k, y: y - ((y - view.y) * k) / view.k };
    redraw();
  };
  const whole = () => {
    moved.current = null;
    makeRoom();
    redraw();
  };
  useImperativeHandle(actions, () => ({ fit: whole, zoom, redraw, focus: () => at.current?.focus() }));
  const zoomRef = useRef(zoom);
  zoomRef.current = zoom;
  useEffect(() => {
    const el = canvas.current!;
    // React's own wheel events can't keep the page from scrolling.
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const from = el.getBoundingClientRect();
      zoomRef.current(Math.exp(-e.deltaY * (e.deltaMode ? 0.05 : 0.0015)), e.clientX - from.left, e.clientY - from.top);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);

  const pointed = (e: { clientX: number; clientY: number }) => {
    if (!plan) return null;
    const from = canvas.current!.getBoundingClientRect();
    return hit(plan.layout, plan.routes, seen(), e.clientX - from.left, e.clientY - from.top, (id) => pictures.has(id));
  };
  const drag = useRef<{ x: number; y: number; view: View; moved: boolean } | null>(null);
  /** What the first of two presses hit: by the second, something else may be there. */
  const pressed = useRef<Chosen>(null);
  const onMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const d = drag.current;
    if (d && plan) {
      const [dx, dy] = [e.clientX - d.x, e.clientY - d.y];
      if (!d.moved && Math.hypot(dx, dy) < 5) return;
      d.moved = true;
      pressed.current = null;
      moved.current = { k: d.view.k, x: d.view.x + dx, y: d.view.y + dy };
      e.currentTarget.style.cursor = "grabbing";
      return redraw();
    }
    const over = pointed(e);
    e.currentTarget.style.cursor = over ? "pointer" : "";
    const id = over && ("node" in over ? over.node : over.edge);
    if (id === hover.current) return;
    hover.current = id;
    redraw();
  };
  const endDrag = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const d = drag.current;
    drag.current = null;
    e.currentTarget.style.cursor = "";
    if (d && !d.moved && e.type === "pointerup") {
      onChoose(pointed(e), true);
      at.current?.focus({ preventScroll: true });
    }
  };

  const finder = useMemo(() => (graph ? finders(graph) : new Map<string, { by: string; edge: GraphEdge }>()), [graph]);
  /** What the menu needs to know of an entry or a tie, as attributes. */
  const menuOf = (what: Chosen): Record<string, string> => {
    if (!graph || !what) return {};
    if ("edge" in what) {
      const e = graph.edges.find((x) => x.id === what.edge)!;
      return tieData(e, words);
    }
    const n = graph.nodes.find((x) => x.id === what.node)!;
    const via = finder.get(n.id)?.edge;
    return { picture: `entry:${n.id}`, name: n.name, title: `${named(n.name)}, ${n.type_name}`, ties: "true", ...(n.archived && { archived: "true" }), ...(via && { kind: via.kind, kindName: words.kindName(via.kind) }) };
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (!graph || !focused || e.ctrlKey || e.altKey || e.metaKey) return;
    const ring = graph.nodes.filter((n) => n.step === focused.step);
    const i = ring.indexOf(focused);
    const go = (n: string | undefined) => n !== undefined && onChoose({ node: n });
    const does: Record<string, () => void> = {
      ArrowRight: () => go(ring[(i + 1) % ring.length].id),
      ArrowLeft: () => go(ring.at(i - 1)!.id),
      ArrowUp: () => go(graph.nodes.find((n) => finder.get(n.id)?.by === focused.id)?.id),
      ArrowDown: () => go(finder.get(focused.id)?.by),
      Escape: () => onChoose(null),
      "+": () => zoom(1.3),
      "=": () => zoom(1.3),
      "-": () => zoom(1 / 1.3),
      "0": whole,
    };
    if (!Object.hasOwn(does, e.key)) return;
    e.preventDefault();
    does[e.key]();
  };

  return (
    <div ref={box} className="ties-chart">
      <canvas
        ref={canvas}
        aria-hidden="true"
        onPointerDown={(e) => {
          if (e.button !== 0 || !plan) return;
          e.currentTarget.setPointerCapture?.(e.pointerId);
          drag.current = { x: e.clientX, y: e.clientY, view: seen(), moved: false };
        }}
        onPointerMove={onMove}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onPointerLeave={() => {
          if (drag.current || hover.current === null) return;
          hover.current = null;
          redraw();
        }}
        // Only mouse events count presses.
        onMouseDown={(e) => {
          if (e.button !== 0) return;
          const first = pressed.current;
          if (e.detail !== 2) return void (pressed.current = pointed(e));
          const n = first && "node" in first && first.node !== graph?.nodes[0].id && graph?.nodes.find((x) => x.id === first.node);
          if (!n) return;
          e.preventDefault(); // the focus stays on the chart
          drag.current = pressed.current = null;
          at.current?.focus({ preventScroll: true });
          onCentre(n);
        }}
        // The menu asks what it was opened on, and here that is a point of a picture.
        onContextMenu={(e) => {
          const over = pointed(e);
          for (const k of Object.keys(e.currentTarget.dataset)) delete e.currentTarget.dataset[k];
          Object.assign(e.currentTarget.dataset, menuOf(over));
          if (over) onChoose(over);
        }}
      />
      <button
        ref={at}
        type="button"
        className="ties-at"
        aria-label={edgeId ? words.wholeTie(graph!.edges.find((e) => e.id === edgeId)!) : focused ? named(focused.name) : name}
        aria-describedby="ties-keys"
        onKeyDown={onKey}
        onClick={() => focused && focused.step > 0 && onCentre(focused)}
        {...attributes(menuOf(edgeId ? { edge: edgeId } : focused ? { node: focused.id } : null))}
      />
      <p id="ties-keys" className="sr-only">{T.ties.canvas(name)}. {T.ties.keysHow}</p>
      <span className="ties-zoom">
        <button type="button" className="ghost icon" aria-label={T.ties.zoomIn} title={T.ties.zoomIn} onClick={() => zoom(1.3)}><ZoomIn {...icon} /></button>
        <button type="button" className="ghost icon" aria-label={T.ties.zoomOut} title={T.ties.zoomOut} onClick={() => zoom(1 / 1.3)}><ZoomOut {...icon} /></button>
        <button type="button" className="ghost icon" aria-label={T.ties.fit} title={T.ties.fit} onClick={whole}><Maximize {...icon} /></button>
      </span>
      {children}
    </div>
  );
}
