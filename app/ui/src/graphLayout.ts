// Where everything on a chart of ties goes (#22): worked out from the ties alone, so the same ties always make the
// same picture. Rings are steps from the centre. Nothing here knows about the screen's pixels or colours.
import type { Graph, GraphEdge, GraphNode } from "./api";

export type Point = { x: number; y: number };
export type Box = Point & { w: number; h: number };
/** A line from `a` to `b`, bent towards `q`. */
export type Route = { a: Point; q: Point; b: Point };
/** `rings`: the radius of each step's ring, from the first. They are `stretch` times as wide as high. */
export type Layout = {
  places: Map<string, Point>;
  rings: number[];
  outer: number;
  stretch: number;
  /** How many times as large as a mark an entry's picture can be without touching its neighbours. */
  grow: number;
};
/** The centre's place on the screen, and how many pixels a unit is. */
export type View = Point & { k: number };
export type Size = { w: number; h: number };
export type Inset = { left: number; right: number; top: number; bottom: number };

/** From one ring to the next. */
const GAP = 115;
/** The least from one entry's middle to another's. */
const APART = 30;
/** An entry's mark at a scale of 1, from its middle; the centre's is half as large again. */
const MARK = 12;
const MOST_GROWN = 1.75;

/** How far out entries at these angles must be to stay `APART`. */
function room(angles: number[]) {
  if (angles.length < 2) return 0;
  const gaps = angles.map((a, i) => (angles[i + 1] ?? angles[0] + 2 * Math.PI) - a);
  return APART / (2 * Math.sin(Math.min(Math.PI, ...gaps) / 2));
}

/** Each entry stands beyond the one that found it, in a slice as wide as what comes after it needs. */
export function layout(graph: Graph, stretch: number): Layout {
  const { nodes } = graph;
  const finder = finders(graph);
  // An entry comes after the one that found it, so one pass from the end counts, and one from the start places.
  const leaves = new Map<string, number>();
  for (const n of [...nodes].reverse()) {
    const own = leaves.get(n.id) ?? 1;
    leaves.set(n.id, own);
    const by = finder.get(n.id)?.by;
    if (by !== undefined) leaves.set(by, (leaves.get(by) ?? 0) + own);
  }
  const north = -Math.PI / 2;
  /** The entry's slice, and where the next one found from it starts. */
  const slices = new Map<string, { from: number; width: number; next: number }>();
  const rings: { id: string; angle: number }[][] = [];
  for (const n of nodes) {
    const by = finder.get(n.id)?.by;
    const around = by === undefined ? undefined : slices.get(by)!;
    const from = around ? around.next : north;
    const width = around ? (around.width * leaves.get(n.id)!) / leaves.get(by!)! : 2 * Math.PI;
    if (around) around.next += width;
    slices.set(n.id, { from, width, next: from });
    (rings[n.step] ??= []).push({ id: n.id, angle: from + width / 2 });
  }
  const places = new Map<string, Point>([[nodes[0].id, { x: 0, y: 0 }]]);
  const radii: number[] = [];
  let outer = 0;
  for (const ring of rings.slice(1)) {
    const least = outer + GAP;
    // A crowded ring becomes up to four narrow ones, its entries taking turns.
    let bands = 0;
    let radius = 0;
    do {
      bands++;
      const each = Array.from({ length: bands }, (_, b) => ring.filter((_, i) => i % bands === b).map((r) => r.angle));
      radius = Math.max(least, ...each.map(room));
    } while (bands < 4 && radius > least * 1.2);
    ring.forEach(({ id, angle }, i) => {
      const r = radius + (i % bands) * APART;
      places.set(id, { x: Math.cos(angle) * r * stretch, y: Math.sin(angle) * r });
    });
    radii.push(radius + ((bands - 1) * APART) / 2);
    outer = radius + (bands - 1) * APART;
  }
  const all = [...places.values()];
  let least = Infinity;
  for (let i = 0; i < all.length; i++) for (let j = 0; j < i; j++) least = Math.min(least, Math.hypot(all[i].x - all[j].x, all[i].y - all[j].y));
  return { places, rings: radii, outer, stretch, grow: Math.max(1, Math.min(MOST_GROWN, (0.45 * least) / MARK)) };
}

/** For each entry but the centre: the tie that found it, and from whom. */
export function finders(graph: Graph): Map<string, { by: string; edge: GraphEdge }> {
  const edges = new Map(graph.edges.map((e) => [e.id, e]));
  return new Map(
    graph.nodes.flatMap((n) => {
      const edge = n.via === null ? undefined : edges.get(n.via);
      return edge ? [[n.id, { by: edge.source === n.id ? edge.target : edge.source, edge }] as const] : [];
    }),
  );
}

/** How an entry is tied to the centre, from there on: each entry with the tie that leads to it. */
export function chain(graph: Graph, id: string): { node: GraphNode; edge?: GraphEdge }[] {
  const nodes = new Map(graph.nodes.map((n) => [n.id, n]));
  const finder = finders(graph);
  const way: { node: GraphNode; edge?: GraphEdge }[] = [];
  for (let at: string | undefined = id; at !== undefined && nodes.has(at); at = finder.get(at)?.by) way.unshift({ node: nodes.get(at)!, edge: finder.get(at)?.edge });
  return way;
}

/** A line for every tie; several between the same two are bent apart, and one from an entry to itself is a loop. */
export function routes(graph: Graph, { places }: Layout): Map<string, Route> {
  const finding = new Set(graph.nodes.map((n) => n.via));
  const between = new Map<string, number>();
  return new Map(
    graph.edges.map((e) => {
      const [a, b] = [places.get(e.source)!, places.get(e.target)!];
      const pair = [e.source, e.target].sort().join("|");
      const nth = between.get(pair) ?? 0;
      between.set(pair, nth + 1);
      if (e.source === e.target) {
        const wide = 26 + nth * 14;
        return [e.id, { a: { x: a.x - 6, y: a.y }, q: { x: a.x, y: a.y - wide * 2.6 }, b: { x: a.x + 6, y: a.y } }];
      }
      // Seen from the same end whichever way the tie goes, so that two never fall on one another.
      const side = (e.source < e.target ? 1 : -1) * (nth % 2 ? -1 : 1);
      const bend = side * ((finding.has(e.id) ? 0.05 : 0.15) + nth * 0.08);
      return [e.id, { a, b, q: { x: (a.x + b.x) / 2 - (b.y - a.y) * bend, y: (a.y + b.y) / 2 + (b.x - a.x) * bend } }];
    }),
  );
}
/** The point at `t`, from 0 to 1, along a line. */
export const along = ({ a, q, b }: Route, t: number): Point => ({
  x: (1 - t) ** 2 * a.x + 2 * (1 - t) * t * q.x + t * t * b.x,
  y: (1 - t) ** 2 * a.y + 2 * (1 - t) * t * q.y + t * t * b.y,
});

export const toScreen = (view: View, p: Point): Point => ({ x: view.x + p.x * view.k, y: view.y + p.y * view.k });
/** An entry's mark on the screen, half its width. */
export const markSize = (view: View, step: number) => Math.max(3.5, (step === 0 ? 1.5 : 1) * MARK * Math.min(view.k, 1.25));

/** Smaller than this a picture can't be made out, so all entries have their marks. */
const LEAST_PICTURE = 10;
export const picturesShow = (l: Layout, view: View) => markSize(view, 1) * l.grow >= LEAST_PICTURE;
/** An entry's mark, or its picture, which is as much larger as its neighbours leave room for. */
export const sizeOf = (l: Layout, view: View, step: number, pictured: boolean) => markSize(view, step) * (!pictured || !picturesShow(l, view) ? 1 : step ? l.grow : MOST_GROWN);

/** The whole chart, as large as the free part of the window allows. */
export function fit(l: Layout, size: Size, inset: Inset): View {
  const [w, h] = [Math.max(80, size.w - inset.left - inset.right), Math.max(80, size.h - inset.top - inset.bottom)];
  const k = Math.min(w / 2 / (l.outer * l.stretch), h / 2 / l.outer, 1.15);
  return { x: inset.left + w / 2, y: inset.top + h / 2, k };
}

/** What is at a point of the screen: an entry, else a line. */
export function hit(l: Layout, lines: Map<string, Route>, view: View, x: number, y: number, pictured: (id: string) => boolean = () => false): { node: string } | { edge: string } | null {
  let best: { node: string } | { edge: string } | null = null;
  let least = Infinity;
  let first = true;
  for (const [id, p] of l.places) {
    const s = toScreen(view, p);
    const d = Math.hypot(s.x - x, s.y - y);
    if (d < least && d <= Math.max(10, sizeOf(l, view, first ? 0 : 1, pictured(id)) + 4)) [best, least] = [{ node: id }, d];
    first = false;
  }
  if (best) return best;
  least = 6;
  for (const [id, line] of lines) {
    let from = toScreen(view, line.a);
    for (let i = 1; i <= 12; i++) {
      const to = toScreen(view, along(line, i / 12));
      const [dx, dy] = [to.x - from.x, to.y - from.y];
      const t = Math.max(0, Math.min(1, ((x - from.x) * dx + (y - from.y) * dy) / (dx * dx + dy * dy || 1)));
      const d = Math.hypot(from.x + dx * t - x, from.y + dy * t - y);
      if (d < least) [best, least] = [{ edge: id }, d];
      from = to;
    }
  }
  return best;
}

export const meet = (a: Box, b: Box) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
export type Wanted = { id: string; at: Point; r: number; w: number; h: number; must?: boolean };
/**
 * Room for names beside their marks, the first first: under it, over it, or at a side. One without room gets none.
 * `must`: may cover marks and reach over the edge of the window, but never cover another name.
 */
export function place(wanted: Wanted[], marks: Box[], size: Size = { w: Infinity, h: Infinity }): Map<string, Box> {
  const placed = new Map<string, Box>();
  for (const { id, at, r, w, h, must } of wanted) {
    const sides = [
      { x: at.x - w / 2, y: at.y + r + 3 },
      { x: at.x - w / 2, y: at.y - r - 3 - h },
      { x: at.x + r + 5, y: at.y - h / 2 },
      { x: at.x - r - 5 - w, y: at.y - h / 2 },
    ].map((p) => ({ ...p, w, h }));
    const others = [...placed.values()];
    const free = sides.filter((box) => !others.some((o) => meet(box, o)));
    const spot = free.find((box) => box.x >= 0 && box.y >= 0 && box.x + w <= size.w && box.y + h <= size.h && !marks.some((m) => meet(box, m))) ?? (must ? free[0] : undefined);
    if (spot) placed.set(id, spot);
  }
  return placed;
}
