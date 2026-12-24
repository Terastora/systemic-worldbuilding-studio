import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { GraphPreset } from "./bindings/GraphPreset";
import { openPages } from "./testing";
import Workspace from "./Workspace";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 9, created_at: "2026-12-21T00:00:00Z", archived: false };
const page = (id: string) => ({
  id, type_id: "house", type_name: "House", name: "The Crown", summary: "", body_md: "", canon_status: "canon", canon_label: "Canon", attributes: "{}",
  dates_meta: "{}", dates_unread: [], linked_from: [], archived_links: [], box_caption: "", sources: "", author_notes: "", links: [], archived: false, own_version: true, aliases: [], tags: [], attachments: [], calculated: [],
});
const kind = (id: string, name: string) => ({
  id, key: id, name, forward_label: "", inverse_label: "", wording: { forward_past: "", inverse_past: "", by_field: null }, directed: true, acyclic: false,
  source_must_exist: false, target_must_exist: false, allowed_source_types: [], allowed_target_types: [], max_sources: null, max_targets: null, fields: [], used: 0,
});
const view = (id: string, name: string, more: Partial<GraphPreset> = {}): GraphPreset => ({ id, name, depth: 3, kinds: ["blood"], archived: true, unsure: false, broken: false, ...more });
type Args = { id?: string; preset?: GraphPreset; query?: { centre: string } };
let views: GraphPreset[];
beforeEach(() => {
  localStorage.clear();
  views = [view("v1", "Bloodlines"), view("v2", "Old oaths", { depth: 1, kinds: ["gone"] })];
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, { id, preset }: Args = {}) => {
    if (cmd === "save_graph_preset") {
      if (preset!.name === "Taken" || views.some((v) => v.name === preset!.name && v.id !== preset!.id)) throw { kind: "Refused", message: "There is already a saved view called that" };
      if (preset!.id && !views.some((v) => v.id === preset!.id)) throw { kind: "NotFound", message: "This saved view was not found" };
      const saved = { ...preset!, id: preset!.id || "new" };
      views = [...views.filter((v) => v.id !== saved.id), saved];
      return saved;
    }
    if (cmd === "delete_graph_preset") return void (views = views.filter((v) => v.id !== id));
    return {
      graph_presets: views,
      neighbourhood: { nodes: [{ id: "crown", name: "The Crown", type_id: "house", type_name: "House", step: 0, via: null, archived: false, canon_status: "canon", from: "", to: "", more: 0 }], edges: [], cut: false, cut_ties: false, hidden: 0 },
      list_timelines: [{ id: "canon", name: "Canon", parent_id: null }], list_categories: [{ type_id: "house", key: "house", name: "House", count: 1 }],
      list_entries: [{ id: "crown", name: "The Crown", summary: "", aliases: [] }], get_entry: page("crown"), list_canon_statuses: [], calendar_year_days: 365,
      list_pictures: {}, relationship_types: [kind("blood", "Blood"), kind("oath", "Oath")], relationships: [],
    }[cmd];
  });
});
afterEach(cleanup);

const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 20))));
const sidebar = () => within(screen.getByRole("navigation", { name: "Encyclopedia" }));
const click = async (b: HTMLElement) => (fireEvent.click(b), await settle());
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const openCrown = async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await settle();
  await click(sidebar().getByRole("button", { name: /^House/ }));
  await click(sidebar().getByRole("button", { name: "The Crown" }));
};
const fromSidebar = (name: string) => within(screen.getByRole("navigation", { name: "Encyclopedia" })).getByRole("button", { name });
const openTies = async () => (await openCrown(), await click(fromSidebar("Chart of ties")));
const items = () => screen.getAllByRole("menuitem").map((i) => i.textContent!.trim());
const choose = (name: string | RegExp) => click(screen.getByRole("menuitem", { name }));
const query = () => invoke.mock.calls.filter(([cmd]) => cmd === "neighbourhood").at(-1)![1].query;
const sent = () => invoke.mock.calls.filter(([cmd]) => /_graph_preset$/.test(cmd)).map(([cmd, a]) => [cmd, a.preset ?? a.id]);
const current = () => within(openPages()).getAllByRole("button").find((b) => b.getAttribute("aria-current"))!.textContent;

test("a_view_in_the_sidebar_opens_the_chart_of_the_open_entry_with_it", async () => {
  await openCrown();
  await click(sidebar().getByRole("button", { name: /^Bloodlines/ }));
  expect(current()).toBe("Ties of The Crown");
  expect(query()).toEqual({ centre: "crown", depth: 3, kinds: ["blood"], archived: true, unsure: false });
  expect(sidebar().getByRole("button", { name: /^Bloodlines/ }).getAttribute("aria-current")).toBe("true");
  expect(button("Saved views: Bloodlines")).toBeTruthy();
});

test("a_view_of_a_kind_that_is_gone_shows_nothing_rather_than_everything_and_says_so", async () => {
  await openTies();
  await click(button("Saved views"));
  expect(items()).toEqual(["Bloodlines3 steps", "Old oaths1 step, 1 kind no longer exists", "Save this view…"]);
  await choose(/^Old oaths/);
  expect(query()).toMatchObject({ depth: 1, kinds: [] });
});

test("what_is_shown_is_saved_under_a_name_and_a_refusal_keeps_the_dialog", async () => {
  await openTies();
  await click(screen.getByRole("checkbox", { name: /^Oath/ }));
  await click(button("Saved views"));
  await choose("Save this view…");
  const dialog = within(screen.getByRole("dialog", { name: "Save this view" }));
  expect(dialog.getByText(/2 steps; Blood; ties that aren't settled are shown; archived entries are hidden/)).toBeTruthy();
  const name = dialog.getByRole("textbox", { name: "Name" });
  expect(document.activeElement).toBe(name);
  fireEvent.change(name, { target: { value: "Taken" } });
  await click(dialog.getByRole("button", { name: "Save" }));
  expect(dialog.getByRole("alert").textContent).toContain("already");
  fireEvent.change(name, { target: { value: "Kin" } });
  await click(dialog.getByRole("button", { name: "Save" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(sent().at(-1)).toEqual(["save_graph_preset", { id: "", name: "Kin", depth: 2, kinds: ["blood"], archived: false, unsure: true, broken: false }]);
  expect(button("Saved views: Kin")).toBeTruthy();
});

test("a_changed_view_says_so_and_can_be_saved_over_with_undo", async () => {
  await openTies();
  await click(button("Saved views"));
  await choose(/^Bloodlines/);
  await click(button("Saved views: Bloodlines"));
  expect(items().slice(2)).toEqual(["Save this view…", "Rename “Bloodlines”…", "Delete “Bloodlines”"]);
  await choose("Save this view…");
  await click(button("Cancel"));
  await click(button("4 steps"));
  await click(button("Saved views: Bloodlines, changed"));
  await choose("Save changes to “Bloodlines”");
  expect(sent().at(-1)![1]).toEqual(view("v1", "Bloodlines", { depth: 4 }));
  expect(button("Saved views: Bloodlines")).toBeTruthy();
  await click(button("Undo"));
  expect(sent().at(-1)![1]).toEqual(view("v1", "Bloodlines"));
  expect(button("Saved views: Bloodlines, changed")).toBeTruthy();
});

test("right_click_on_a_view_lists_all_that_can_be_done_with_it", async () => {
  await openTies();
  const line = () => sidebar().getByRole("button", { name: /^Bloodlines/ });
  fireEvent.contextMenu(line());
  expect(items()).toEqual(["Use “Bloodlines”", "Rename “Bloodlines”…", "Replace with what is shown now", "Delete “Bloodlines”", "Save this view…"]);
  await choose("Rename “Bloodlines”…");
  const box = screen.getByRole<HTMLInputElement>("textbox", { name: "Name" });
  expect(box.value).toBe("Bloodlines");
  fireEvent.change(box, { target: { value: "Kin" } });
  fireEvent.submit(box.form!);
  await settle();
  expect(sent().at(-1)![1]).toEqual(view("v1", "Kin"));
  fireEvent.contextMenu(sidebar().getByRole("button", { name: /^Kin/ }));
  await choose("Delete “Kin”");
  expect(sent().at(-1)).toEqual(["delete_graph_preset", "v1"]);
  expect(sidebar().queryByRole("button", { name: /^Kin/ })).toBeNull();
  await click(button("Undo"));
  expect(sent().at(-1)![1]).toEqual(view("", "Kin"));
  expect(sidebar().getByRole("button", { name: /^Kin/ })).toBeTruthy();
});

const inSidebar = (name: string) => sidebar().queryByRole("button", { name });
const menuOf = (name: string) => fireEvent.contextMenu(inSidebar(name)!);

test("undoing_a_replacement_keeps_a_name_given_since", async () => {
  await openTies();
  menuOf("Bloodlines");
  await choose("Replace with what is shown now");
  expect(views.find((v) => v.id === "v1")).toMatchObject({ depth: 2, kinds: null });
  views = views.map((v) => (v.id === "v1" ? { ...v, name: "Kin" } : v)); // in another window
  await click(button("Undo"));
  expect(views.find((v) => v.id === "v1")).toEqual(view("v1", "Kin"));
});

test("a_deleted_view_whose_name_was_taken_comes_back_under_a_free_one", async () => {
  await openTies();
  await click(inSidebar("Bloodlines")!);
  menuOf("Bloodlines");
  await choose("Delete “Bloodlines”");
  views = [...views, view("v3", "bloodlines"), view("v4", "Bloodlines 2")];
  await click(button("Undo"));
  expect(views.at(-1)).toEqual(view("new", "Bloodlines 3"));
  expect(screen.getByText("Brought back as “Bloodlines 3”")).toBeTruthy();
  expect(button("Saved views: Bloodlines 3")).toBeTruthy();
});

test("bringing_a_view_back_is_offered_again_if_it_fails", async () => {
  await openTies();
  menuOf("Bloodlines");
  await choose("Delete “Bloodlines”");
  invoke.mockImplementationOnce(async () => { throw { kind: "Io", message: "the disk is full" }; });
  await click(button("Undo"));
  expect(screen.getByText(/the disk is full/)).toBeTruthy();
  await click(button("Undo"));
  expect(inSidebar("Bloodlines")).toBeTruthy();
});

test("the_list_is_read_again_when_a_menu_opens_and_after_a_failure", async () => {
  await openTies();
  views = [...views, view("v3", "From another window")];
  await click(button("Saved views"));
  expect(items()[2]).toBe("From another window3 steps");
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  menuOf("Bloodlines");
  await settle();
  views = views.filter((v) => v.id !== "v1");
  await choose("Replace with what is shown now");
  expect(views.map((v) => v.id)).toEqual(["v2", "v3"]);
  expect(screen.getByText(/This saved view was not found/)).toBeTruthy();
  expect(inSidebar("Bloodlines")).toBeNull();
});

test("renaming_keeps_what_another_window_made_of_the_view", async () => {
  await openTies();
  menuOf("Bloodlines");
  await choose("Rename “Bloodlines”…");
  views = views.map((v) => (v.id === "v1" ? { ...v, depth: 4 } : v));
  const box = screen.getByRole<HTMLInputElement>("textbox", { name: "Name" });
  fireEvent.change(box, { target: { value: "Kin" } });
  fireEvent.submit(box.form!);
  await settle();
  expect(views.find((v) => v.id === "v1")).toEqual(view("v1", "Kin", { depth: 4 }));
});

test("a_view_that_cannot_be_read_can_only_be_deleted", async () => {
  views = [view("v1", "Worn", { broken: true, kinds: [] })];
  await openTies();
  const before = query();
  await click(screen.getByRole("button", { name: "Worn can't be read" }));
  expect(screen.getByText(/^“Worn” can't be read/)).toBeTruthy();
  expect(query()).toEqual(before);
  fireEvent.contextMenu(screen.getByRole("button", { name: "Worn can't be read" }));
  expect(items()).toEqual(["Delete “Worn”"]);
  await choose("Delete “Worn”");
  expect(views).toEqual([]);
  expect(screen.getByText("Deleted the saved view “Worn”")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
});

test("without_a_chart_a_view_offers_only_what_works", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await settle();
  fireEvent.contextMenu(sidebar().getByRole("button", { name: /^Bloodlines/ }));
  expect(items()).toEqual(["Use “Bloodlines”", "Rename “Bloodlines”…", "Delete “Bloodlines”"]);
  await choose("Use “Bloodlines”");
  expect(screen.getByText(/^Open an entry first/)).toBeTruthy();
});
