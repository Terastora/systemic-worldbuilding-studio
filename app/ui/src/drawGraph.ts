// Draws a chart of ties (#22) on a canvas, in the look of the app's maps: rings of dots, bent routes, names with an edge.
import type { Graph } from "./api";
import { along, type Box, type Layout, markSize, meet, place, type Point, type Route, type Size, sizeOf, toScreen, type View, type Wanted } from "./graphLayout";
import { named, when } from "./shown";
import { T } from "./texts";

/** The theme's own colours (theme.css). */
export type Ink = Record<"fg" | "strong" | "muted" | "accent" | "panel" | "mark", string> & { font: string };
export const INKS = ["fg", "strong", "muted", "accent", "panel", "mark"] as const;

/** Reads them; with Windows' high contrast, which leaves a canvas alone, the system's own. */
export function readInk(): Ink {
  const css = getComputedStyle(document.documentElement);
  const font = css.getPropertyValue("--display") || "sans-serif";
  if (!window.matchMedia?.(HIGH_CONTRAST).matches) return { ...(Object.fromEntries(INKS.map((c) => [c, css.getPropertyValue(`--${c}`)])) as Omit<Ink, "font">), font };
  const probe = document.body.appendChild(document.createElement("span"));
  probe.style.setProperty("forced-color-adjust", "none");
  const system = (name: string) => ((probe.style.color = name), getComputedStyle(probe).color || name);
  const [text, ground, mark] = ["CanvasText", "Canvas", "Highlight"].map(system);
  probe.remove();
  return { fg: text, strong: text, muted: text, mark: text, accent: mark, panel: ground, font };
}
export const HIGH_CONTRAST = "(forced-colors: active)";

/** A kind's line, never told by colour alone. After the last they start again. */
export const LINES: { dash: number[]; width: number; double?: boolean }[] = [
  { dash: [], width: 2 },
  { dash: [0.1, 6], width: 3 },
  { dash: [], width: 2, double: true },
  { dash: [12, 5, 0.1, 5], width: 2 },
  { dash: [], width: 4 },
  { dash: [3, 4], width: 2 },
];
const UNSURE = [9, 7];
/** A type's mark: corners around its middle, none for a round one. After the last they start again. */
export const SHAPES: Point[][] = [
  [],
  [[-0.85, -0.85], [0.85, -0.85], [0.85, 0.85], [-0.85, 0.85]],
  [[0, -1.2], [1.2, 0], [0, 1.2], [-1.2, 0]],
  [[0, -1.15], [1.15, 0.85], [-1.15, 0.85]],
  [[-0.6, -1], [0.6, -1], [1.15, 0], [0.6, 1], [-0.6, 1], [-1.15, 0]],
].map((corners) => corners.map(([x, y]) => ({ x, y })));

export type Drawing = {
  graph: Graph;
  layout: Layout;
  routes: Map<string, Route>;
  view: View;
  size: Size;
  /** By the id of a kind, and of a type. */
  lineOf: (kind: string) => number;
  shapeOf: (type: string) => number;
  /** The kinds without a direction have no arrow. */
  directed: (kind: string) => boolean;
  /** The entry or tie that is chosen, the entries on its way to the centre, and the ties of that way. */
  chosen: string | null;
  way: Set<string>;
  hover: string | null;
  /** The panels lying on the chart: no name goes under them. */
  covered: Box[];
  /** Of the entries that have one, once it is read. */
  pictures: Map<string, CanvasImageSource>;
};
/** Smaller than this, a picture can't be made out, so its entry has the mark. */
const LEAST_PICTURE = 10;

const MANY = 200;
const short = (name: string) => (name.length > 28 ? `${name.slice(0, 27).trimEnd()}…` : name);

export function drawGraph(pen: CanvasRenderingContext2D, d: Drawing, ink: Ink) {
  const { graph, layout, routes, view, size } = d;
  const centre = graph.nodes[0].id;
  const pictured = (id: string) => (markSize(view, 1) * layout.grow >= LEAST_PICTURE ? d.pictures.get(id) : undefined);
  const radius = (n: Graph["nodes"][number]) => sizeOf(layout, view, n.step, !!pictured(n.id));
  const at = new Map(graph.nodes.map((n) => [n.id, toScreen(view, layout.places.get(n.id)!)]));
  const font = (px: number, weight = 400) => (pen.font = `${weight} ${px}px ${ink.font}`);
  pen.clearRect(0, 0, size.w, size.h);
  pen.lineJoin = "round";

  const rings = layout.rings.map((r) => ({ x: r * layout.stretch * view.k, y: r * view.k }));
  pen.lineCap = "round";
  pen.setLineDash([0.1, 6]);
  pen.strokeStyle = ink.muted;
  pen.lineWidth = 1.6;
  for (const r of rings) {
    pen.beginPath();
    pen.ellipse(view.x, view.y, r.x, r.y, 0, 0, 2 * Math.PI);
    pen.stroke();
  }

  // Close together, full lines would be one grey surface: only those of the entry looked at are drawn as such.
  const thin = graph.edges.length > MANY && view.k < 1;
  const faint = Math.max(0.12, Math.min(0.3, 150 / graph.edges.length));
  const looked = (id: string) => id === d.chosen || id === d.hover;
  const pills: { text: string; line: Route }[] = [];
  const trace = (l: Route) => {
    pen.beginPath();
    pen.moveTo(l.a.x, l.a.y);
    pen.quadraticCurveTo(l.q.x, l.q.y, l.b.x, l.b.y);
  };
  const order = { thin: 0, full: 1, hot: 2 };
  const lines = graph.edges.map((edge) => {
    const hot = d.way.has(edge.id) || looked(edge.id);
    return { edge, hot, how: hot ? ("hot" as const) : thin && !looked(edge.source) && !looked(edge.target) ? ("thin" as const) : ("full" as const) };
  });
  for (const { edge, hot, how } of lines.sort((a, b) => order[a.how] - order[b.how])) {
    const own = routes.get(edge.id)!;
    const line = { a: toScreen(view, own.a), q: toScreen(view, own.q), b: toScreen(view, own.b) };
    const colour = hot ? ink.accent : ink.fg;
    if (how === "thin") {
      pen.setLineDash([]);
      pen.lineWidth = 1;
      pen.strokeStyle = colour;
      pen.globalAlpha = faint;
      trace(line);
      pen.stroke();
      pen.globalAlpha = 1;
      continue;
    }
    const style = LINES[d.lineOf(edge.kind)];
    const width = style.double ? 6 : style.width + (hot ? 0.8 : 0);
    // An edge in the ground's colour, so that lines that cross stay apart and show on any map.
    pen.setLineDash([]);
    trace(line);
    pen.strokeStyle = ink.panel;
    pen.globalAlpha = 0.7;
    pen.lineWidth = width + 3;
    pen.stroke();
    pen.globalAlpha = 1;
    pen.lineCap = style.double ? "butt" : "round";
    pen.setLineDash(edge.unsure ? UNSURE : style.dash);
    pen.strokeStyle = colour;
    pen.lineWidth = width;
    trace(line);
    pen.stroke();
    if (style.double) {
      pen.strokeStyle = ink.panel;
      pen.lineWidth = 2.4;
      trace(line);
      pen.stroke();
    }
    pen.lineCap = "round";
    pen.setLineDash([]);
    if (d.directed(edge.kind) && edge.source !== edge.target) {
      const [p, next] = [along(line, 0.62), along(line, 0.66)];
      pen.save();
      pen.translate(p.x, p.y);
      pen.rotate(Math.atan2(next.y - p.y, next.x - p.x));
      pen.beginPath();
      pen.moveTo(8, 0);
      pen.lineTo(-5, -6);
      pen.lineTo(-2, 0);
      pen.lineTo(-5, 6);
      pen.closePath();
      pen.strokeStyle = ink.panel;
      pen.lineWidth = 2.5;
      pen.stroke();
      pen.fillStyle = colour;
      pen.fill();
      pen.restore();
    }
    if (edge.unsure) {
      const p = along(line, 0.38);
      pen.beginPath();
      pen.arc(p.x, p.y, 8, 0, 2 * Math.PI);
      pen.fillStyle = ink.panel;
      pen.fill();
      pen.strokeStyle = colour;
      pen.lineWidth = 1;
      pen.stroke();
      pen.fillStyle = colour;
      font(12, 600);
      pen.textAlign = "center";
      pen.textBaseline = "middle";
      pen.fillText(T.ties.doubt, p.x, p.y + 1);
    }
    if (hot) pills.push({ text: edge.phrase, line });
  }

  for (const n of graph.nodes) {
    const p = at.get(n.id)!;
    const r = radius(n);
    if (p.x < -40 || p.y < -40 || p.x > size.w + 40 || p.y > size.h + 40) continue;
    pen.save();
    pen.translate(p.x, p.y);
    pen.strokeStyle = ink.accent;
    if (n.id === centre) {
      for (const [far, width] of [[r + 7, 2], [r + 13, 1]]) {
        pen.beginPath();
        pen.arc(0, 0, far, 0, 2 * Math.PI);
        pen.lineWidth = width;
        pen.stroke();
      }
      for (let i = 0; i < 8; i++) {
        pen.beginPath();
        pen.moveTo(0, -r - 13);
        pen.lineTo(0, -r - (i % 2 ? 18 : 23));
        pen.stroke();
        pen.rotate(Math.PI / 4);
      }
    } else if (d.way.has(n.id) || looked(n.id)) {
      pen.beginPath();
      pen.arc(0, 0, r + (looked(n.id) ? 7 : 4), 0, 2 * Math.PI);
      pen.lineWidth = n.id === d.chosen ? 2.5 : 1.5;
      pen.stroke();
    }
    const mark = (r: number) => {
      const shape = SHAPES[d.shapeOf(n.type_id)];
      pen.beginPath();
      if (shape.length) for (const c of shape) pen.lineTo(c.x * r, c.y * r);
      else pen.arc(0, 0, r, 0, 2 * Math.PI);
      pen.closePath();
    };
    const picture = pictured(n.id);
    if (picture) {
      pen.beginPath();
      pen.arc(0, 0, r, 0, 2 * Math.PI);
      pen.fillStyle = ink.panel;
      pen.fill();
      pen.save();
      pen.clip();
      pen.imageSmoothingQuality = "high";
      if (n.archived) pen.globalAlpha = 0.45;
      pen.drawImage(picture, -r, -r, 2 * r, 2 * r);
      pen.restore();
      pen.strokeStyle = n.archived ? ink.muted : n.id === centre ? ink.accent : ink.mark;
      pen.lineWidth = 2;
      pen.stroke();
      // The type's mark stays, at the lower right edge.
      pen.translate(r * 0.72, r * 0.72);
      mark(Math.max(5, r * 0.28));
    } else mark(r);
    // An archived entry is hollow.
    pen.fillStyle = n.archived ? ink.panel : n.id === centre ? ink.accent : ink.mark;
    pen.fill();
    pen.strokeStyle = n.archived ? ink.muted : ink.panel;
    pen.lineWidth = 2;
    pen.stroke();
    pen.restore();
  }

  // Names: the centre, what is chosen or pointed at and its way, the first step, then whoever has room.
  const rank = (id: string, step: number) => (id === centre ? 0 : looked(id) ? 1 : d.way.has(id) ? 2 : step + 2);
  const names = [...graph.nodes]
    .sort((a, b) => rank(a.id, a.step) - rank(b.id, b.step))
    .flatMap((n) => {
      const p = at.get(n.id)!;
      if (p.x < 0 || p.y < 0 || p.x > size.w || p.y > size.h) return [];
      const must = rank(n.id, n.step) < 3;
      const text = must ? named(n.name) : short(named(n.name));
      const more = n.more > 0 && (looked(n.id) || n.id === centre) ? T.ties.plus(n.more) : "";
      const sub = [must && !d.way.has(n.id) || looked(n.id) ? when(n.from, n.to) : "", more].filter(Boolean).join(" · ");
      font(16, 600);
      const wide = pen.measureText(text).width;
      font(12.5);
      return [{ id: n.id, at: p, r: radius(n) + (n.id === centre ? 24 : looked(n.id) ? 12 : 0), w: Math.max(wide, sub ? pen.measureText(sub).width : 0) + 8, h: sub ? 38 : 21, must, text, sub, archived: n.archived }];
    });
  const marks: Box[] = graph.nodes.map((n) => {
    const [p, r] = [at.get(n.id)!, radius(n)];
    return { x: p.x - r, y: p.y - r, w: 2 * r, h: 2 * r };
  });
  marks.push(...d.covered);
  const placed = place(names satisfies Wanted[], marks, size);
  pen.textAlign = "center";
  pen.textBaseline = "top";
  const write = (text: string, x: number, y: number, colour: string) => {
    pen.lineWidth = 5;
    pen.strokeStyle = ink.panel;
    pen.strokeText(text, x, y);
    pen.fillStyle = colour;
    pen.fillText(text, x, y);
  };
  for (const n of names) {
    const box = placed.get(n.id);
    if (!box) continue;
    const x = box.x + box.w / 2;
    font(16, 600);
    write(n.text, x, box.y + 2, n.archived ? ink.muted : ink.strong);
    if (!n.sub) continue;
    font(12.5);
    write(n.sub, x, box.y + 21, ink.muted);
  }

  // The words on the chosen way and the rings' numbers go where nothing else is, or not at all.
  const taken = [...placed.values(), ...marks];
  const pill = (text: string, spots: Point[], colour: string, edge?: string) => {
    font(12.5);
    const w = pen.measureText(text).width + 14;
    const box = spots.map((p) => ({ x: p.x - w / 2, y: p.y - 10, w, h: 20 })).find((b) => !taken.some((t) => meet(b, t)));
    if (!box) return;
    taken.push(box);
    pen.beginPath();
    pen.roundRect(box.x, box.y, box.w, box.h, 10);
    pen.fillStyle = ink.panel;
    pen.fill();
    if (edge) {
      pen.strokeStyle = edge;
      pen.lineWidth = 1;
      pen.stroke();
    }
    pen.fillStyle = colour;
    pen.textBaseline = "middle";
    pen.fillText(text, box.x + w / 2, box.y + 11);
  };
  for (const p of pills) pill(p.text, [0.4, 0.34, 0.46, 0.28, 0.78].map((t) => along(p.line, t)), ink.strong, ink.accent);
  rings.forEach((r, i) => {
    const spots = [3.72, 3.4, 4.1, 5.7, 5.3, 6, 2.4, 0.7].map((angle) => ({ x: view.x + Math.cos(angle) * r.x, y: view.y + Math.sin(angle) * r.y }));
    pill(T.ties.steps(i + 1), spots, ink.muted);
  });
}
