import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Graph, GraphEdge, GraphNode } from "./api";
import { drawGraph } from "./drawGraph";
import { fit, layout, routes, toScreen } from "./graphLayout";
import { openPages } from "./testing";
import Workspace from "./Workspace";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 7, created_at: "2026-12-21T00:00:00Z", archived: false };
const names: Record<string, string> = { crown: "The Crown", aldric: "Aldric", maud: "Maud", vail: "House Vail" };
const page = (id: string) => ({ id, type_id: "house", type_name: "House", name: names[id], summary: "", body_md: "", canon_status: "canon", canon_label: "Canon", attributes: "{}", dates_meta: "{}", linked_from: [], links: [], archived: false, own_version: true, aliases: [], tags: [] });
const kind = (id: string, name: string, directed = true) => ({ id, key: id, name, forward_label: "", inverse_label: "", wording: { forward_past: "", inverse_past: "", by_field: null }, directed, acyclic: false, source_must_exist: false, target_must_exist: false, allowed_source_types: [], allowed_target_types: [], max_sources: null, max_targets: null, fields: [], used: 1 });
const node = (id: string, step: number, via: string | null, more: Partial<GraphNode> = {}): GraphNode => ({ id, name: names[id], type_id: "house", type_name: "House", step, via, archived: false, canon_status: "canon", from: "", to: "", more: 0, ...more });
const edge = (id: string, of: string, source: string, target: string, phrase: string, inverse_phrase: string, more: Partial<GraphEdge> = {}): GraphEdge => ({ id, kind: of, source, target, phrase, inverse_phrase, from: "", to: "", canon_status: "canon", unsure: false, claimed_by: null, ...more });
const crown = (): Graph => ({
  nodes: [node("crown", 0, null), node("aldric", 1, "t1"), node("vail", 1, "t2"), node("maud", 2, "t3", { more: 4 })],
  edges: [
    edge("t1", "reign", "aldric", "crown", "rules", "ruled by", { from: "year 1", to: "year 9" }),
    edge("t2", "oath", "vail", "crown", "sworn to", "holds the oath of", { unsure: true, canon_status: "disputed", claimed_by: "Maud" }),
    edge("t3", "blood", "aldric", "maud", "parent of", "child of"),
    edge("t4", "oath", "maud", "vail", "sworn to", "holds the oath of"),
  ],
  cut: false,
});
type Args = Record<string, unknown> & { query?: { centre: string; depth: number } };
let answer: (args: Args) => unknown;
let related: unknown[];
beforeEach(() => {
  localStorage.clear();
  related = [];
  answer = ({ query }) => (query!.centre === "crown" ? crown() : { nodes: [node(query!.centre, 0, null)], edges: [], cut: false });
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
const openTies = async () => (await openCrown(), await click(button("Chart of ties")));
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
  await click(button("Chart of ties"));
  expect(screen.getByText(/^Open an entry first/)).toBeTruthy();
  expect(asked()).toEqual([]);
  cleanup();
  await openTies();
  expect(current()).toBe("Ties of The Crown");
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Ties of The Crown");
  expect(asked()).toEqual([{ timeline: "canon", query: { centre: "crown", depth: 2, kinds: null, archived: false, unsure: true } }]);
  expect(screen.getByText("House. 3 entries within 2 steps, in Canon.")).toBeTruthy();
  expect(button("Chart of ties").getAttribute("aria-current")).toBe("page");
});

test("steps_kinds_and_ticks_ask_again_and_stay_for_the_next_entry", async () => {
  await openTies();
  await click(button("3 steps"));
  await click(screen.getByRole("checkbox", { name: /^Oath/ }));
  await click(screen.getByRole("checkbox", { name: /^unsure/ }));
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
  await act(async () => waiting[1]({ nodes: [node("crown", 0, null)], edges: [], cut: false }));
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
    "Fit the whole chart", "Zoom in", "Zoom out", "Show as a list", "One step more", "One step less", "Hide unsure ties", "Show archived entries",
    "Back", "All commands", "Choose a picture…",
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
  expect(screen.getByRole("group", { name: "How is it related?" })).toBeTruthy();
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
    graph, layout: plan, routes: routes(graph, plan), view: fit(plan, size, { left: 0, right: 0, top: 0, bottom: 0 }), size, covered: [], hover: null,
    lineOf: (k) => kinds.indexOf(k), shapeOf: () => 0, directed: () => true, chosen: "aldric", way: new Set(["crown", "t1", "aldric"]),
  }, { fg: "", strong: "", muted: "", accent: "", panel: "", mark: "", font: "x" });
  expect(written).toEqual(expect.arrayContaining(["The Crown", "Aldric", "Maud", "House Vail", "rules", "?", "1 step", "2 steps"]));
  expect(new Set(dashes)).toEqual(new Set(["", "0.1,6", "9,7"])); // whole, dotted, and unsure
});

test("a_change_anywhere_reads_the_ties_again_and_what_was_typed_is_saved_first", async () => {
  const before = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: Args) => (cmd === "update_entry" ? { entry: { ...page("crown"), name: "The Old Crown" }, problems: [] } : before(cmd, args)));
  await openCrown();
  await click(button("Edit"));
  fireEvent.change(screen.getByLabelText("Name"), { target: { value: "The Old Crown" } });
  await click(button("Chart of ties"));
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
  await click(button("Chart of ties"));
  await settle();
  expect(asked().length).toBeLessThan(6);
  expect(invoke.mock.calls.filter(([cmd]) => cmd === "update_entry").length).toBeLessThan(6);
});
