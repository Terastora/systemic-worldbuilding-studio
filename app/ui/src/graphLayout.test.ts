import { expect, test } from "vitest";
import type { Graph, GraphEdge, GraphNode } from "./api";
import { type Box, chain, fit, hit, layout, place, routes, toScreen } from "./graphLayout";

const node = (id: string, step = 0, via: string | null = null): GraphNode => ({ id, name: id.toUpperCase(), type_id: "p", type_name: "Person", step, via, archived: false, canon_status: "canon", from: "", to: "", more: 0 });
const edge = (id: string, source: string, target: string): GraphEdge => ({ id, kind: "k", source, target, phrase: "parent of", inverse_phrase: "child of", from: "", to: "", canon_status: "canon", fact: true, unsure: false, claimed_by: null });
/** A tree: each entry `kids(n)` times, breadth first, up to `most`. */
function tree(depth: number, kids: (n: number) => number, most = 500): Graph {
  const g: Graph = { nodes: [node("n0")], edges: [], cut: false, cut_ties: false, hidden: 0 };
  for (let i = 0; i < g.nodes.length; i++) {
    const at = g.nodes[i];
    for (let k = 0; at.step < depth && k < kids(i) && g.nodes.length < most; k++) {
      const id = `n${g.nodes.length}`;
      g.edges.push(edge(`e${id}`, at.id, id));
      g.nodes.push(node(id, at.step + 1, `e${id}`));
    }
  }
  return g;
}
const crowded = tree(3, (n) => (n === 0 ? 46 : (n * 7) % 11));

test("the_centre_is_in_the_middle_and_every_step_is_farther_out", () => {
  const g = tree(3, (n) => 1 + (n % 3));
  const l = layout(g, 1);
  expect(l.places.get("n0")).toEqual({ x: 0, y: 0 });
  const far = (step: number) => g.nodes.filter((n) => n.step === step).map((n) => Math.hypot(l.places.get(n.id)!.x, l.places.get(n.id)!.y));
  expect(Math.max(...far(1))).toBeLessThan(Math.min(...far(2)));
  expect(Math.max(...far(2))).toBeLessThan(Math.min(...far(3)));
  expect(l.rings).toHaveLength(3);
});

test("the_same_ties_make_the_same_picture_and_no_two_entries_touch", () => {
  const hub = tree(2, (n) => (n === 0 ? 200 : n < 10 ? 30 : 0));
  const line = tree(4, () => 1);
  const lopsided = tree(3, (n) => (n === 0 ? 2 : n === 1 ? 40 : n === 5 ? 40 : 0));
  expect(crowded.nodes.length).toBeGreaterThan(250);
  for (const g of [crowded, hub, line, lopsided, tree(1, () => 0)])
    for (const stretch of [1, 1.6]) {
      const one = layout(g, stretch);
      expect(layout(structuredClone(g), stretch)).toEqual(one);
      const all = [...one.places.values()];
      expect(all).toHaveLength(g.nodes.length);
      const near = all.flatMap((a, i) => all.slice(i + 1).map((b) => Math.hypot(a.x - b.x, a.y - b.y)));
      expect(near.reduce((m, d) => Math.min(m, d), Infinity)).toBeGreaterThan(29);
    }
});

test("an_entry_is_hit_where_its_picture_is_and_not_where_none_is_drawn", () => {
  const plan = layout(tree(1, () => 3), 1);
  const at = (k: number, x: number) => hit(plan, new Map(), { k, x: 0, y: 0 }, x, 0, () => true);
  expect(at(1, 30)).toEqual({ node: "n0" });
  expect(at(0.3, 14)).toBeNull();
});

test("five_hundred_entries_are_laid_out_at_once", () => {
  const g = tree(3, (n) => (n === 0 ? 46 : 11));
  expect(g.nodes).toHaveLength(500);
  layout(g, 1.5);
  // Alone about 12 ms. The best of five and room to spare: other work on the machine makes it slower, a layout gone wrong takes seconds.
  const times = Array.from({ length: 5 }, () => {
    const start = performance.now();
    layout(g, 1.5);
    routes(g, layout(g, 1.5));
    return performance.now() - start;
  });
  expect(Math.min(...times)).toBeLessThan(200);
});

test("a_chart_fits_into_the_free_part_of_the_window", () => {
  const l = layout(crowded, 1.5);
  const view = fit(l, { w: 1000, h: 600 }, { left: 260, right: 20, top: 20, bottom: 40 });
  for (const p of l.places.values()) {
    const s = toScreen(view, p);
    expect(s.x).toBeGreaterThan(260);
    expect(s.x).toBeLessThan(980);
    expect(s.y).toBeGreaterThan(20);
    expect(s.y).toBeLessThan(560);
  }
  // A single entry isn't blown up.
  expect(fit(layout(tree(1, () => 0), 1), { w: 1000, h: 600 }, { left: 0, right: 0, top: 0, bottom: 0 }).k).toBeLessThan(1.3);
});

test("names_never_overlap_and_the_first_ones_win", () => {
  const l = layout(crowded, 1.5);
  const view = fit(l, { w: 1000, h: 600 }, { left: 0, right: 0, top: 0, bottom: 0 });
  const wanted = crowded.nodes.map((n) => ({ id: n.id, at: toScreen(view, l.places.get(n.id)!), r: n.step ? 5 : 18, w: 90, h: 22 }));
  const placed = place(wanted, wanted.map((n) => ({ x: n.at.x - n.r, y: n.at.y - n.r, w: 2 * n.r, h: 2 * n.r })), { w: 1000, h: 600 });
  const meet = (a: Box, b: Box) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
  const boxes = [...placed.values()];
  expect(placed.has("n0")).toBe(true);
  expect(boxes.length).toBeGreaterThan(5);
  expect(boxes.length).toBeLessThan(crowded.nodes.length);
  expect(boxes.every((b) => b.x >= 0 && b.y >= 0 && b.x + b.w <= 1000 && b.y + b.h <= 600)).toBe(true);
  expect(boxes.some((a, i) => boxes.slice(i + 1).some((b) => meet(a, b)))).toBe(false);
});

test("a_name_that_must_show_does_so_among_marks_but_never_on_another_name", () => {
  const at = { x: 100, y: 100 };
  const wall = [{ x: 0, y: 0, w: 300, h: 300 }];
  const item = { id: "a", at, r: 5, w: 50, h: 20 };
  expect(place([item], wall).size).toBe(0);
  expect(place([{ ...item, must: true }], wall).size).toBe(1);
  const four = ["a", "b", "c", "d", "e", "f"].map((id) => ({ ...item, id, must: true }));
  expect(place(four, wall).size).toBeLessThan(6);
});

test("pointing_finds_the_entry_first_then_the_line", () => {
  const g = tree(1, () => 2);
  const l = layout(g, 1);
  const r = routes(g, l);
  const view = { x: 300, y: 200, k: 1 };
  const at = toScreen(view, l.places.get("n1")!);
  expect(hit(l, r, view, at.x + 5, at.y)).toEqual({ node: "n1" });
  expect(hit(l, r, view, 300, 200)).toEqual({ node: "n0" });
  const { a, q, b } = r.get("en1")!;
  const middle = toScreen(view, { x: a.x / 4 + q.x / 2 + b.x / 4, y: a.y / 4 + q.y / 2 + b.y / 4 });
  expect(hit(l, r, view, middle.x, middle.y + 2)).toEqual({ edge: "en1" });
  expect(hit(l, r, view, 5, 5)).toBeNull();
});

test("several_ties_between_the_same_two_have_lines_of_their_own", () => {
  const g = tree(1, (n) => (n === 0 ? 1 : 0));
  g.edges.push(edge("back", "n1", "n0"), edge("again", "n0", "n1"));
  const r = routes(g, layout(g, 1));
  const middles = [...r.values()].map((l) => `${Math.round(l.q.x)} ${Math.round(l.q.y)}`);
  expect(new Set(middles).size).toBe(3);
});

test("the_way_from_the_centre_goes_tie_by_tie", () => {
  const g = tree(3, () => 1);
  expect(chain(g, "n3").map((s) => [s.edge?.id, s.node.id])).toEqual([[undefined, "n0"], ["en1", "n1"], ["en2", "n2"], ["en3", "n3"]]);
  expect(chain(g, "n0")).toHaveLength(1);
});
