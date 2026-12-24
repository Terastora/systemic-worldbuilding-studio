import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Graph, GraphEdge, GraphNode } from "./api";
import { drawGraph } from "./drawGraph";
import { fit, layout, routes, sizeOf, toScreen } from "./graphLayout";
import { openPages } from "./testing";
import Workspace from "./Workspace";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 7, created_at: "2026-12-21T00:00:00Z", archived: false };
const names: Record<string, string> = { crown: "The Crown", aldric: "Aldric", maud: "Maud", vail: "House Vail" };
const page = (id: string) => ({ id, type_id: "house", type_name: "House", name: names[id], summary: "", body_md: "", canon_status: "canon", canon_label: "Canon", attributes: "{}", dates_meta: "{}", dates_unread: [], linked_from: [], archived_links: [], box_caption: "", sources: "", author_notes: "", links: [], archived: false, own_version: true, aliases: [], tags: [], calculated: [] });
const kind = (id: string, name: string, directed = true) => ({ id, key: id, name, forward_label: "", inverse_label: "", wording: { forward_past: "", inverse_past: "", by_field: null }, directed, acyclic: false, source_must_exist: false, target_must_exist: false, allowed_source_types: [], allowed_target_types: [], max_sources: null, max_targets: null, fields: [], used: 1 });
const node = (id: string, step: number, via: string | null, more: Partial<GraphNode> = {}): GraphNode => ({ id, name: names[id], type_id: "house", type_name: "House", step, via, archived: false, canon_status: "canon", from: "", to: "", more: 0, ...more });
const edge = (id: string, of: string, source: string, target: string, phrase: string, inverse_phrase: string, more: Partial<GraphEdge> = {}): GraphEdge => ({ id, kind: of, source, target, phrase, inverse_phrase, from: "", to: "", canon_status: "canon", fact: true, unsure: false, claimed_by: null, ...more });
const crown = (): Graph => ({
  nodes: [node("crown", 0, null), node("aldric", 1, "t1"), node("vail", 1, "t2"), node("maud", 2, "t3", { more: 4 })],
  edges: [
    edge("t1", "reign", "aldric", "crown", "rules", "ruled by", { from: "year 1", to: "year 9" }),
    edge("t2", "oath", "vail", "crown", "sworn to", "holds the oath of", { unsure: true, fact: false, canon_status: "disputed", claimed_by: "Maud" }),
    edge("t3", "blood", "aldric", "maud", "parent of", "child of"),
    edge("t4", "oath", "maud", "vail", "sworn to", "holds the oath of"),
  ],
  cut: false, cut_ties: false, hidden: 0,
});
type Args = Record<string, unknown> & { query?: { centre: string; depth: number } };
let answer: (args: Args) => unknown;
let related: unknown[];
beforeEach(() => {
  localStorage.clear();
  related = [];
  answer = ({ query }) => (query!.centre === "crown" ? crown() : { nodes: [node(query!.centre, 0, null)], edges: [], cut: false, cut_ties: false, hidden: 0 });
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: Args = {}) => {
    if (cmd === "neighbourhood") return answer(args);
    return {
      list_timelines: [{ id: "canon", name: "Canon", parent_id: null }, { id: "alt", name: "No crown", parent_id: "canon" }],
      list_categories: [{ type_id: "house", key: "house", name: "House", count: 1 }],
      list_entries: [{ id: "crown", name: "The Crown", summary: "", aliases: [] }],
      get_entry: page(args.id as string), list_canon_statuses: [{ key: "canon", label: "Canon" }, { key: "disputed", label: "Disputed" }],
      calendar_year_days: 365, list_pictures: {}, relationship_types: [kind("blood", "Blood"), kind("oath", "Oath"), kind("reign", "Reign")], relationships: related,
      entry_history: [], history_info: { changes: 0, bytes: 0, keep_days: 90 },
    }[cmd];
  });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 20))));
const sidebar = () => screen.getByRole("navigation", { name: "Encyclopedia" });
const click = async (b: HTMLElement) => (fireEvent.click(b), await settle());
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const openCrown = async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await settle();
  await click(within(sidebar()).getByRole("button", { name: /^House/ }));
  await click(within(sidebar()).getByRole("button", { name: "The Crown" }));
};
const inSidebar = (name: string) => within(sidebar()).getByRole("button", { name });
const openTies = async () => (await openCrown(), await click(inSidebar("Chart of ties")));
const asked = () => invoke.mock.calls.filter(([cmd]) => cmd === "neighbourhood").map(([, a]) => a);
const at = () => document.querySelector<HTMLElement>(".ties-at")!;
const key = async (k: string) => (fireEvent.keyDown(at(), { key: k }), await settle());
const card = () => screen.getByRole("complementary", { name: "Chosen" });
const items = () => screen.getAllByRole("menuitem").map((i) => i.textContent!.trim());
const choose = (name: string | RegExp) => click(screen.getByRole("menuitem", { name }));
const current = () => within(openPages()).getAllByRole("button").find((b) => b.getAttribute("aria-current"))!.textContent;

test("the_line_under_tools_opens_the_ties_of_the_entry_that_is_open", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await settle();
  await click(inSidebar("Chart of ties"));
  expect(screen.getByText(/^Open an entry first/)).toBeTruthy();
  expect(asked()).toEqual([]);
  cleanup();
  await openTies();
  expect(current()).toBe("Ties of The Crown");
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Ties of The Crown");
  expect(asked()).toEqual([{ timeline: "canon", query: { centre: "crown", depth: 2, kinds: null, archived: false, unsure: true } }]);
  expect(screen.getByText("House. 3 entries within 2 steps, in Canon.")).toBeTruthy();
  expect(inSidebar("Chart of ties").getAttribute("aria-current")).toBe("page");
});

test("the_page_of_an_entry_leads_to_its_chart", async () => {
  await openCrown();
  await click(within(screen.getByRole("main")).getByRole("button", { name: "Chart of ties" }));
  expect(current()).toBe("Ties of The Crown");
});

test("steps_kinds_and_ticks_ask_again_and_stay_for_the_next_entry", async () => {
  await openTies();
  await click(button("3 steps"));
  await click(screen.getByRole("checkbox", { name: /^Oath/ }));
  await click(screen.getByRole("checkbox", { name: /^not settled/ }));
  await click(screen.getByRole("checkbox", { name: /^archived/ }));
  const query = { depth: 3, kinds: ["blood", "reign"], archived: true, unsure: false };
  expect(asked().at(-1)).toEqual({ timeline: "canon", query: { centre: "crown", ...query } });
  await key("ArrowUp");
  await key("ArrowUp");
  await click(within(card()).getByRole("button", { name: "Make centre" }));
  expect(asked().at(-1)).toEqual({ timeline: "canon", query: { centre: "maud", ...query } });
  // With every kind off nothing is followed, which is not the same as no filter.
  await click(screen.getByRole("checkbox", { name: /^Blood/ }));
  await click(screen.getByRole("checkbox", { name: /^Reign/ }));
  expect(asked().at(-1)!.query).toMatchObject({ kinds: [] });
});

test("the_keyboard_walks_the_chart_and_what_is_chosen_is_said_and_explained", async () => {
  await openTies();
  expect(at().getAttribute("aria-label")).toBe("The Crown");
  await key("ArrowUp");
  expect(at().getAttribute("aria-label")).toBe("Aldric");
  await key("ArrowUp");
  expect(at().getAttribute("aria-label")).toBe("Maud");
  expect(within(card()).getByText("House, 2 steps from The Crown")).toBeTruthy();
  expect([...card().querySelectorAll("li")].map((l) => l.textContent)).toEqual(["The Crown ruled by Aldric, year 1 to year 9", "Aldric parent of Maud", "Maud"]);
  expect(card().textContent).toContain("2 ties drawn, 4 more");
  const said = document.querySelector(".ties > .sr-only[aria-live=polite]")!;
  expect(said.textContent).toBe("Maud. House, 2 steps from The Crown. The Crown ruled by Aldric, year 1 to year 9; Aldric parent of Maud");
  await key("ArrowDown");
  await key("ArrowRight");
  expect(at().getAttribute("aria-label")).toBe("House Vail");
  expect(card().textContent).toContain("Disputed");
  expect(card().textContent).toContain("claimed by Maud");
  await key("ArrowRight");
  expect(at().getAttribute("aria-label")).toBe("Aldric");
  await key("Escape");
  expect(at().getAttribute("aria-label")).toBe("The Crown");
  expect(screen.queryByRole("complementary", { name: "Chosen" })).toBeNull();
});

test("making_another_the_centre_reuses_the_tab_and_back_returns", async () => {
  await openTies();
  await key("ArrowUp");
  at().focus();
  await click(at());
  expect(current()).toBe("Ties of Aldric");
  expect(document.activeElement).toBe(at());
  expect(within(openPages()).queryByText("Ties of The Crown")).toBeNull();
  expect(screen.getByText(/Nothing is tied to it here yet/)).toBeTruthy();
  await click(button(/^Back/));
  expect(current()).toBe("Ties of The Crown");
});

test("a_slow_answer_for_another_entry_or_timeline_is_not_shown", async () => {
  const waiting: ((g: Graph) => void)[] = [];
  answer = () => new Promise((r) => waiting.push(r as (g: Graph) => void));
  await openTies();
  fireEvent.change(screen.getByRole("combobox", { name: /timeline/i }), { target: { value: "alt" } });
  await settle();
  expect(waiting).toHaveLength(2);
  await act(async () => waiting[1]({ nodes: [node("crown", 0, null)], edges: [], cut: false, cut_ties: false, hidden: 0 }));
  await act(async () => waiting[0](crown()));
  expect(screen.getByText(/^House\. No entry within 2 steps, in No crown\./)).toBeTruthy();
});

test("a_centre_that_is_not_in_the_timeline_says_so_and_other_problems_are_shown", async () => {
  answer = () => Promise.reject({ kind: "NotFound", message: "entry crown was not found" });
  await openTies();
  expect(document.querySelector(".ties .empty")!.textContent).toContain("The Crown");
  expect(screen.queryByText(/was not found/)).toBeNull();
  cleanup();
  answer = () => Promise.reject({ kind: "Db", message: "disk busy" });
  await openTies();
  expect(screen.getByRole("alert").textContent).toBe("disk busy");
});

test("the_list_says_every_tie_once", async () => {
  await openTies();
  await click(button("List"));
  const rows = [...document.querySelectorAll(".ties-list li")];
  expect(rows.map((r) => r.querySelector(".entry-name")!.textContent)).toEqual(["The Crown", "Aldric", "House Vail", "Maud"]);
  expect([...document.querySelectorAll(".ties-reads > span")].map((s) => s.textContent!.trim())).toEqual([
    "rules The Crown, year 1 to year 9", "sworn to The Crown Disputedclaimed by Maud", "child of Aldric", "sworn to House Vail",
  ]);
  fireEvent.contextMenu(rows[3]);
  expect(items()).toContain("Show as a chart");
  expect(items()).not.toContain("Zoom in+");
  await choose(/^Make Maud the centre/);
  expect(current()).toBe("Ties of Maud");
  expect(button("List").getAttribute("aria-pressed")).toBe("true");
});

test("an_entrys_menu_on_the_chart_lists_everything", async () => {
  await openTies();
  await key("ArrowUp");
  fireEvent.contextMenu(at());
  expect(items().map((i) => i.replace(/(Enter|Alt\+.*|Ctrl\+.*|[0+−])$/, ""))).toEqual([
    "Make Aldric the centre", "Open Aldric", "Edit Aldric", "History of Aldric", "Add a relationship…", "Archive Aldric",
    "Show only ties of “Reign”", "Hide ties of “Reign”", "Edit the kind “Reign”",
    "Fit the whole chart", "Zoom in", "Zoom out", "Show as a list", "One step more", "One step less", "Hide ties that aren't settled", "Show archived entries", "Save this view…",
    "Back", "All commands", "Choose a picture…", "Choose a background for this entry…",
  ]);
  await choose(/^Show only ties/);
  expect(asked().at(-1)!.query).toMatchObject({ kinds: ["reign"] });
  fireEvent.contextMenu(document.querySelector(".ties-head")!);
  await choose("Show every kind");
  expect(asked().at(-1)!.query).toMatchObject({ kinds: null });
});
test("the_menu_can_go_on_to_an_entrys_page", async () => {
  await openTies();
  fireEvent.contextMenu(document.querySelector(".ties-chart > canvas")!);
  expect(items()).toEqual(expect.arrayContaining(["Open The Crown", "Add a relationship…", "Show as a list"]));
  await choose("Add a relationship…");
  expect(current()).toBe("The Crown");
  expect(screen.getByRole("combobox", { name: "How is it related?" })).toBeTruthy();
});

test("pointing_chooses_an_entry_or_a_line_and_dragging_does_not", async () => {
  Element.prototype.setPointerCapture = () => {}; // jsdom knows of no pointer
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
  await openTies();
  const plan = layout(crown(), 1.3);
  const view = fit(plan, { w: 800, h: 600 }, { left: 70, right: 70, top: 34, bottom: 44 });
  const [from, to] = [toScreen(view, { x: 0, y: 0 }), toScreen(view, plan.places.get("vail")!)];
  const canvas = document.querySelector(".ties-chart > canvas")!;
  const press = async (x: number, y: number, dx = 0) => {
    fireEvent.pointerDown(canvas, { button: 0, clientX: x, clientY: y });
    if (dx) fireEvent.pointerMove(canvas, { clientX: x + dx, clientY: y });
    fireEvent.pointerUp(canvas, { button: 0, clientX: x + dx, clientY: y });
    await settle();
  };
  await press(to.x, to.y, 60);
  expect(screen.queryByRole("complementary", { name: "Chosen" })).toBeNull();
  await press(to.x + 60, to.y);
  expect(within(card()).getByRole("heading", { level: 2 }).textContent).toBe("House Vail");
  await click(button("Fit the whole chart"));
  const middle = { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 };
  await press(middle.x, middle.y);
  expect(within(card()).getByRole("heading", { level: 2 }).textContent).toBe("House Vail sworn to The Crown");
  related = [{ id: "t2", kind: "oath", inverse: true, phrase: "holds the oath of", other: { id: "vail", name: "House Vail", type_name: "House", archived: false }, from: "", to: "", from_lo: null, from_hi: null, to_lo: null, to_hi: null, strength: null, status: "", canon_status: "canon", source: "", notes: "", metadata: "{}", claimed_by: null, own_version: true, removed: false, problems: [] }];
  fireEvent.contextMenu(canvas, { clientX: middle.x, clientY: middle.y });
  expect(items().slice(0, 6)).toEqual(["Make House Vail the centre", "Open House Vail", "Open The Crown", "Edit this relationship…", "Show only ties of “Oath”", "Hide ties of “Oath”"]);
  await choose("Edit this relationship…");
  expect(current()).toBe("House Vail");
  expect(button("Done")).toBeTruthy();
});

test("what_is_drawn_never_depends_on_colour_alone", () => {
  const written: string[] = [];
  const dashes: string[] = [];
  const pen = new Proxy({} as Record<string, unknown>, {
    get: (own, what) => own[what as string] ?? ((...a: unknown[]) => {
      if (what === "fillText") written.push(a[0] as string);
      if (what === "setLineDash") dashes.push(String(a[0]));
      return what === "measureText" ? { width: 40 } : undefined;
    }),
  });
  const graph = crown();
  const plan = layout(graph, 1);
  const size = { w: 800, h: 600 };
  const kinds = ["blood", "oath", "reign"];
  drawGraph(pen as unknown as CanvasRenderingContext2D, {
    graph, layout: plan, routes: routes(graph, plan), view: fit(plan, size, { left: 0, right: 0, top: 0, bottom: 0 }), size, covered: [], hover: null, pictures: new Map(),
    lineOf: (k) => kinds.indexOf(k), shapeOf: () => 0, directed: () => true, chosen: "aldric", way: new Set(["crown", "t1", "aldric"]),
  }, { fg: "", strong: "", muted: "", accent: "", panel: "", mark: "", font: "x" });
  expect(written).toEqual(expect.arrayContaining(["The Crown", "Aldric", "Maud", "House Vail", "rules", "?", "1 step", "2 steps"]));
  expect(new Set(dashes)).toEqual(new Set(["", "0.1,6", "9,7"])); // whole, dotted, and unsure
});

test("an_entry_with_a_picture_shows_it_with_its_types_mark_beside_it", () => {
  const drawn: [object, number][] = [];
  const pen = new Proxy({} as Record<string, unknown>, {
    get: (own, what) => own[what as string] ?? ((...a: unknown[]) => {
      if (what === "drawImage") drawn.push([a[0] as object, a[3] as number]);
      return what === "measureText" ? { width: 40 } : undefined;
    }),
  });
  const graph = crown();
  const plan = layout(graph, 1);
  const size = { w: 800, h: 600 };
  const picture = {} as HTMLCanvasElement;
  const draw = (k: number) => drawGraph(pen as unknown as CanvasRenderingContext2D, {
    graph, layout: plan, routes: routes(graph, plan), view: { k, x: 400, y: 300 }, size, covered: [], hover: null, pictures: new Map([["aldric", picture]]),
    lineOf: () => 0, shapeOf: () => 0, directed: () => true, chosen: null, way: new Set(),
  }, { fg: "", strong: "", muted: "", accent: "", panel: "", mark: "", font: "x" });
  draw(1);
  expect(drawn).toEqual([[picture, 2 * sizeOf(plan, { k: 1, x: 0, y: 0 }, 1, true)]]);
  // Too small to make out: the mark says more.
  draw(0.3);
  expect(drawn.length).toBe(1);
});

test("the_picture_of_an_entry_is_chosen_from_its_card", async () => {
  await openTies();
  await key("ArrowUp");
  const before = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: Args) => (cmd === "list_pictures" ? { "entry:aldric": "a1" } : before(cmd, args)));
  const press = vi.spyOn(HTMLInputElement.prototype, "click");
  await click(within(card()).getByRole("button", { name: "Choose a picture…" }));
  const file = press.mock.contexts[0] as HTMLInputElement;
  fireEvent.change(file, { target: { files: [new File(["x"], "aldric.png")] } });
  await settle();
  const [, sent] = invoke.mock.calls.find(([cmd]) => cmd === "set_picture")!;
  expect(new TextDecoder().decode(sent)).toMatch(/^\["entry:aldric","aldric.png"\]/);
  expect(within(card()).getByRole("button", { name: "Change picture…" })).toBeTruthy();
  fireEvent.contextMenu(at());
  expect(items()).toEqual(expect.arrayContaining(["Change picture…", "Go back to the mark"]));
});

test("a_picture_that_is_refused_is_told_and_stays_told", async () => {
  await openTies();
  await key("ArrowUp");
  const before = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: Args) => {
    if (cmd === "set_picture") throw { message: "this isn't a picture" };
    return before(cmd, args);
  });
  const file = card().querySelector<HTMLInputElement>("input[type=file]")!;
  fireEvent.change(file, { target: { files: [new File(["x"], "aldric.png")] } });
  await settle();
  await settle();
  expect(screen.getByRole("alert").textContent).toBe("this isn't a picture");
});

test("a_change_anywhere_reads_the_ties_again_and_what_was_typed_is_saved_first", async () => {
  const before = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: Args) => (cmd === "update_entry" ? { entry: { ...page("crown"), name: "The Old Crown" }, problems: [] } : before(cmd, args)));
  await openCrown();
  await click(button("Edit"));
  fireEvent.change(screen.getByLabelText("Name"), { target: { value: "The Old Crown" } });
  await click(inSidebar("Chart of ties"));
  const order = invoke.mock.calls.map(([cmd]) => cmd).filter((c) => c === "update_entry" || c === "neighbourhood");
  expect(order.indexOf("update_entry")).toBeLessThan(order.lastIndexOf("neighbourhood"));
  expect(order[0]).toBe("update_entry");
  const reads = asked().length;
  await key("ArrowUp");
  fireEvent.contextMenu(at());
  await choose("Archive Aldric");
  expect(asked().length).toBeGreaterThan(reads);
});

test("a_save_that_fails_is_not_tried_for_ever", async () => {
  const before = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: Args) => (cmd === "update_entry" ? Promise.reject({ kind: "Db", message: "disk busy" }) : before(cmd, args)));
  await openCrown();
  await click(button("Edit"));
  fireEvent.change(screen.getByLabelText("Name"), { target: { value: "The Old Crown" } });
  await click(inSidebar("Chart of ties"));
  await settle();
  expect(asked().length).toBeLessThan(6);
  expect(invoke.mock.calls.filter(([cmd]) => cmd === "update_entry").length).toBeLessThan(6);
});

test("a_doubt_is_named_even_if_the_tie_is_not_marked", async () => {
  const graph = crown();
  Object.assign(graph.edges[0], { fact: false, canon_status: "disputed", unsure: false });
  answer = () => graph;
  await openTies();
  await key("ArrowUp");
  expect(card().textContent).toContain("Disputed");
});

test("ties_to_archived_entries_are_told_and_one_press_shows_them", async () => {
  answer = () => ({ nodes: [node("crown", 0, null)], edges: [], cut: false, cut_ties: false, hidden: 2 });
  await openTies();
  expect(screen.getByText(/2 ties lead to archived entries/)).toBeTruthy();
  expect(screen.queryByText(/Nothing is tied/)).toBeNull();
  await click(button("Show archived entries"));
  expect(asked().at(-1)!.query).toMatchObject({ archived: true });
});

test("what_was_cut_is_said_as_it_is", async () => {
  answer = () => ({ ...crown(), cut_ties: true });
  await openTies();
  expect(screen.getByText(/^House\. 3 entries within 2 steps, in Canon\. .*not every tie/i)).toBeTruthy();
  answer = () => ({ ...crown(), cut: true });
  await click(button("1 step"));
  expect(screen.getByText("3 entries shown of more. Untick a kind to see others.")).toBeTruthy();
  await click(button("3 steps"));
  expect(screen.getByText("3 entries shown of more. Untick a kind or take fewer steps to see others.")).toBeTruthy();
});

test("a_ties_own_actions_can_be_reached_from_the_list_and_the_card", async () => {
  await openTies();
  await key("ArrowUp");
  const inCard = within(card()).getByRole("button", { name: /^ruled by Aldric/ });
  await click(inCard);
  expect(items().slice(0, 4)).toEqual(["Make Aldric the centre", "Open Aldric", "Open The Crown", "Edit this relationship…"]);
  fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
  await settle();
  await click(button("List"));
  const line = within(document.querySelector<HTMLElement>(".ties-list")!).getByRole("button", { name: /^sworn to House Vail/ });
  fireEvent.contextMenu(line);
  expect(items().slice(0, 3)).toEqual(["Make Maud the centre", "Make House Vail the centre", "Open Maud"]);
  expect(items()).toContain("Hide ties of “Oath”");
});

test("the_list_has_the_entries_own_dates", async () => {
  const graph = crown();
  graph.nodes[1] = { ...graph.nodes[1], from: "year 990", to: "year 1042" };
  answer = () => graph;
  await openTies();
  await click(button("List"));
  expect(document.querySelectorAll(".ties-list li")[1].textContent).toContain("year 990 to year 1042");
});

test("the_key_starts_folded_in_a_low_window_and_a_types_mark_never_changes", async () => {
  let low = true;
  const watching = new Set<() => void>();
  window.matchMedia = ((query: string) => ({ get matches() { return low && query.includes("max-height"); }, addEventListener: (_: string, f: () => void) => watching.add(f), removeEventListener: (_: string, f: () => void) => watching.delete(f) })) as unknown as typeof window.matchMedia;
  const graph = crown();
  Object.assign(graph.nodes[1], { type_id: "z", type_name: "Aaa" });
  answer = () => graph;
  const before = invoke.getMockImplementation()!;
  const types = [{ type_id: "z", key: "z", name: "Aaa", count: 1 }, { type_id: "house", key: "house", name: "House", count: 1 }];
  invoke.mockImplementation(async (cmd: string, args: Args) => (cmd === "list_categories" ? types : before(cmd, args)));
  try {
    await openTies();
  } finally {
    Reflect.deleteProperty(window, "matchMedia");
  }
  const key = document.querySelector<HTMLDetailsElement>(".ties-key")!;
  expect(key.open).toBe(false);
  // It follows the window while the chart is open.
  low = false;
  watching.forEach((f) => f());
  expect(key.open).toBe(true);
  low = true;
  watching.forEach((f) => f());
  expect(key.open).toBe(false);
  // By the universe's types, in an order that a new one doesn't change; not by what is on this chart.
  const marks = [...document.querySelectorAll(".ties-marks li")];
  expect(marks.map((m) => [m.textContent!.trim(), !!m.querySelector("circle")])).toEqual([["Aaa", false], ["House", true]]);
});

/** A chart of 900 by 600, with the key at the left and the card at the bottom right. */
const laidOut = () => {
  Element.prototype.setPointerCapture = () => {};
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(900);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
  const box = (left: number, top: number, right: number, bottom: number) => ({ left, top, right, bottom, x: left, y: top, width: right - left, height: bottom - top }) as DOMRect;
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    return this.matches(".ties-key") ? box(0, 300, 240, 600) : this.matches(".ties-card") ? box(600, 250, 900, 600) : box(0, 0, 900, 600);
  });
};
const where = () => at().style.translate.split(" ").map(parseFloat);
const canvas = () => document.querySelector(".ties-chart > canvas")!;
const press = (x: number, y: number, detail = 1, to = [x, y]) => {
  fireEvent.pointerDown(canvas(), { button: 0, clientX: x, clientY: y });
  fireEvent.mouseDown(canvas(), { button: 0, clientX: x, clientY: y, detail });
  if (to[0] !== x || to[1] !== y) fireEvent.pointerMove(canvas(), { clientX: to[0], clientY: to[1] });
  fireEvent.pointerUp(canvas(), { button: 0, clientX: to[0], clientY: to[1] });
};
const wait = (ms: number) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));
/** Chooses an entry with the keyboard to learn where it is, and lets go of it. */
const placeOf = async (name: string) => {
  const plan = layout(crown(), 1.5);
  const id = Object.keys(names).find((k) => names[k] === name)!;
  return toScreen(fit(plan, { w: 900, h: 600 }, { left: 310, right: 70, top: 34, bottom: 44 }), plan.places.get(id)!);
};

test("a_double_click_centres_what_the_first_press_hit_and_nothing_moves_before", async () => {
  laidOut();
  await openTies();
  const vail = await placeOf("House Vail");
  press(vail.x, vail.y);
  await settle();
  // Marked at once, and still under the pointer; the card is there but lets presses through.
  expect(at().getAttribute("aria-label")).toBe("House Vail");
  expect(where()[0]).toBeCloseTo(vail.x, 0);
  expect(card().className).toContain("held");
  press(vail.x + 2, vail.y, 2);
  await settle();
  expect(current()).toBe("Ties of House Vail");
});

test("after_one_click_the_card_settles_and_a_whole_chart_leaves_it_room", async () => {
  laidOut();
  await openTies();
  const maud = await placeOf("Maud");
  const vail = await placeOf("House Vail");
  const under = [maud, vail].find((p) => p.x > 560 && p.y > 200)!;
  press(under.x, under.y);
  await wait(560);
  expect(card().className).not.toContain("held");
  const free = () => where()[0] <= 560 || where()[1] <= 200;
  expect(free()).toBe(true);
  await click(button("Fit the whole chart"));
  await wait(40);
  expect(free()).toBe(true);
});

test("folding_the_key_and_other_steps_fit_again_but_a_write_leaves_the_chart_where_it_is", async () => {
  laidOut();
  await openTies();
  const [x] = where();
  const details = document.querySelector<HTMLDetailsElement>(".ties-key")!;
  await act(async () => {
    details.open = false;
    fireEvent(details, new Event("toggle"));
  });
  await wait(40);
  expect(where()[0]).toBeLessThan(x);
  const fitted = where();
  press(450, 20, 1, [500, 60]);
  await wait(40);
  expect(where()).not.toEqual(fitted);
  await click(button("3 steps"));
  await wait(40);
  expect(where()).toEqual(fitted);
  // Chosen, then moved out of the window: what is read again after a write must not fetch it back.
  await key("ArrowUp");
  press(450, 20, 1, [2450, 20]);
  await settle();
  await key("ArrowUp");
  press(450, 20, 1, [2450, 20]);
  await wait(40);
  const away = where();
  expect(away[0]).toBe(900);
  const before = asked().length;
  fireEvent.contextMenu(at());
  await choose(/^Archive/);
  await wait(40);
  expect(asked().length).toBeGreaterThan(before);
  expect(where()).toEqual(away);
});

const tabNamed = (name: string) => within(openPages()).getByRole("button", { name });
test("the_charts_tab_closes_like_any_other_and_offers_what_its_entry_can_do", async () => {
  await openTies();
  fireEvent.contextMenu(tabNamed("Ties of The Crown"));
  expect(items()).toEqual(["CloseCtrl+W", "Close others", "Close those to the right", "Close all", "Open The Crown", "Edit The Crown", "History of The Crown", "Add a relationship…", "Archive The Crown", "Choose a picture…", "Choose a background for this entry…"]);
  await choose(/^History of/);
  expect(current()).toBe("The Crown");
  expect(screen.getByRole("dialog", { name: /History/ })).toBeTruthy();
});

test("on_its_entrys_page_the_charts_tab_acts_there_and_knows_what_is_archived", async () => {
  const graph = crown();
  graph.nodes[0].archived = true;
  answer = () => graph;
  await openTies();
  fireEvent.contextMenu(tabNamed("Ties of The Crown"));
  expect(items()).toContain("Restore");
  fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
  await click(tabNamed("The Crown"));
  fireEvent.contextMenu(tabNamed("Ties of The Crown"));
  expect(items().filter((i) => /History/.test(i))).toHaveLength(1);
  await choose(/^Add a relationship/);
  expect(current()).toBe("The Crown");
});

test("files_dropped_or_pasted_on_a_chart_go_nowhere", async () => {
  await openTies();
  const page = document.querySelector<HTMLElement>(".page")!;
  expect(page.className).toBe("page whole");
  expect("takesFiles" in page.dataset).toBe(false);
  const files = [new File(["x"], "a.png", { type: "image/png" })];
  fireEvent.drop(at(), { dataTransfer: { types: ["Files"], files } });
  fireEvent.paste(at(), { clipboardData: { files, getData: () => "" } });
  await settle();
  expect(invoke.mock.calls.some(([cmd]) => /attach/.test(cmd))).toBe(false);
});
