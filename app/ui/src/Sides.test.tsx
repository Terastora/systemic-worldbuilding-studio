import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import axe from "axe-core";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { FieldDef, Related, RelationshipType } from "./api";
import { blankKind } from "./readyKinds";
import { sidesInWords, taken } from "./sideRows";
import "./testing";
import Workspace from "./Workspace";

// Sides of a war and relationships as a row of the fact box (the design's step 7).
const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 13, created_at: "2026-12-21T00:00:00Z", archived: false };
const field = (key: string, more: Partial<FieldDef>): FieldDef => ({ id: `f-${key}`, key, label: key, kind: "text", required: false, indexed: false, min: null, max: null, pattern: null, options: [], target_type: null, ...more });
const kind = (id: string, forward: string, inverse: string, more: Partial<RelationshipType> = {}): RelationshipType => ({ ...blankKind, id, key: id, name: id, forward_label: forward, inverse_label: inverse, used: 1, ...more });
const kinds = [kind("fight", "fought in", "was fought by"), kind("end", "ended", "was ended by"), kind("near", "is near", "is near", { directed: false })];
/** As the core places the first day of a year of 365 days. */
const at = (year: number) => ({ at: year, year: String(year), exact: String(year * 365).padStart(9, "0") });
const tie = (id: string, name: string, years: [number, number] | null = null, more: Partial<Related> = {}): Related => ({
  id, kind: "fight", inverse: true, phrase: "was fought by", other: { id: `e-${id}`, name, type_name: "Realm", archived: false },
  from: years ? `year ${years[0]}` : "", to: years ? `year ${years[1]}` : "", from_lo: years && at(years[0]), from_hi: years && at(years[0]), to_lo: years && at(years[1]), to_hi: years && at(years[1]),
  strength: null, status: "", canon_status: "canon", source: "", notes: "", metadata: "{}", claimed_by: null, own_version: true, removed: false, problems: [], ...more,
});
const sidesField = field("sides", { label: "Sides", kind: "sides", parts: [{ id: "p", label: "Fighters", from: { kind: "fight", inverse: true }, by_dates: true }, { id: "s", label: "Strength", by_dates: false }] });
let ties: Related[];
let war: Record<string, unknown> & { attributes: string };
let fields: FieldDef[];
let instead: (cmd: string, args: Record<string, unknown>) => unknown;
beforeEach(() => {
  localStorage.clear();
  localStorage.setItem("sws.contents", "hidden");
  ties = [tie("crown", "Orrenmark", [1012, 1016]), tie("vail", "House Vail", [1012, 1016]), tie("salt", "Saltmere", [1014, 1016]), tie("lantern", "The Lantern")];
  fields = [sidesField];
  instead = () => undefined;
  war = {
    id: "war", type_id: "war", type_name: "War", name: "The Two Fords", summary: "", body_md: "It began.", canon_status: "canon", canon_label: "Canon", dates_meta: "{}", dates_unread: [],
    attributes: JSON.stringify({ sides: [{ name: "The Crown", of: ["crown", "salt"], text: { s: "22,000" } }, { name: "The League", of: ["vail", "gone"], text: {} }] }),
    linked_from: [], links: [], archived_links: [], box_caption: "", sources: "", author_notes: "", archived: false, own_version: true, aliases: [], tags: [], calculated: [], attachments: [],
  };
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: Record<string, unknown> = {}) => {
    const own = instead(cmd, args);
    if (own !== undefined) return own;
    if (cmd === "update_entry") return { entry: (war = { ...war, ...(args.patch as object) }), problems: [] };
    if (cmd === "relationships") return [...ties];
    if (cmd === "add_relationship") {
      const made = tie("new", "Free Ferrymen", null, { other: { id: String(args.other), name: "Free Ferrymen", type_name: "Realm", archived: false } });
      ties.push(made);
      return made;
    }
    if (cmd === "remove_relationship") return void (ties = ties.filter((t) => t.id !== args.id));
    return {
      list_timelines: [{ id: "canon", name: "Canon", parent_id: null }],
      list_categories: [{ type_id: "war", key: "war", name: "Wars", count: 1, parent_type_id: null }, { type_id: "realm", key: "realm", name: "Realm", count: 4, parent_type_id: null }],
      list_entries: [{ id: "war", name: "The Two Fords", summary: "", aliases: [] }], get_entry: war, list_pictures: {}, relationship_types: kinds, calendar_year_days: 365, preview_type_change: [],
      find_entries: [{ id: "ferry", name: "Free Ferrymen", type_name: "Realm", summary: "", aliases: [] }, { id: "e-lantern", name: "The Lantern", type_name: "Realm", summary: "", aliases: [] }],
      list_canon_statuses: [{ key: "canon", label: "Canon" }, { key: "disputed", label: "Disputed" }],
      get_type: { id: "war", key: "war", name: "War", parent_type_id: null, schema_version: 1, fields, inherited: [], entry_count: 1, child_count: 0 },
    }[cmd];
  });
});
afterEach(cleanup);

const settle = (ms = 20) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));
const click = async (b: HTMLElement) => (b.focus(), fireEvent.click(b), await settle());
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const open = async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await settle();
  const side = () => within(screen.getByRole("navigation", { name: "Encyclopedia" }));
  await click(side().getByRole("button", { name: /^Wars/ }));
  await click(side().getByRole("button", { name: "The Two Fords" }));
};
const block = () => document.querySelector<HTMLElement>(".sides")!;
const names = (list: Element | null | undefined) => [...(list?.querySelectorAll("li .linked") ?? [])].map((x) => x.textContent!.trim());
/** Who stands in a line of the type, side by side. */
const cells = (line = 0) => [...block().querySelectorAll(".side-row")][line].querySelectorAll(".side-cell");
const people = () => [...cells()].map(names);
const stored = () => JSON.parse(war.attributes).sides;
const sent = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);
const menu = (on: Element) => (fireEvent.contextMenu(on), screen.getAllByRole("menuitem").map((i) => i.childNodes[2]?.textContent ?? i.textContent!.trim()));
const choose = async (name: string | RegExp) => click(screen.getByRole("menuitem", { name }));
const type = async (box: HTMLElement, value: string) => (fireEvent.change(box, { target: { value } }), await settle());

test("a_page_shows_who_stands_on_each_side_under_their_years", async () => {
  await open();
  expect([...block().querySelectorAll(".side-names > div")].map((d) => d.textContent)).toEqual(["The Crown", "The League"]);
  expect([...block().querySelectorAll("h4")].map((h) => h.textContent)).toEqual(["Fighters", "Strength", "Also took part"]);
  expect(people()).toEqual([["Orrenmark", "Saltmere"], ["House Vail"]]);
  expect([...cells()[0].querySelectorAll(".years")].map((p) => p.textContent)).toEqual(["year 1012 to year 1016", "year 1014 to year 1016"]);
  expect(cells()[0].querySelectorAll("ul")[1].getAttribute("aria-label")).toBe("The Crown, year 1014 to year 1016");
  expect(cells(1)[0].textContent).toContain("22,000");
  expect(names(block().querySelector(".unsided"))).toEqual(["The Lantern"]);
  // A relationship that is gone is passed over, and nothing is written by looking.
  expect(document.body.textContent).not.toContain("gone");
  expect(sent("update_entry")).toEqual([]);
});

test("the_same_years_for_all_need_no_heading_and_a_page_without_sides_names_who_took_part", async () => {
  ties = [tie("crown", "Orrenmark", [1012, 1016]), tie("vail", "House Vail", [1012, 1016])];
  await open();
  expect(block().querySelector(".years")).toBeNull();
  cleanup();
  war.attributes = "{}";
  await open();
  expect(block().querySelector(".side-names")).toBeNull();
  expect(block().querySelector(".unsided h4")!.textContent).toBe("Took part");
  cleanup();
  ties = [];
  await open();
  expect(block()).toBeNull();
});

test("adding_to_a_side_asks_only_who_and_makes_a_real_relationship", async () => {
  await open();
  await click(button("Edit"));
  await click(button("Add to Fighters, The League"));
  const who = within(block()).getByRole("combobox");
  expect(document.activeElement).toBe(who);
  await type(who, "Free");
  // What is new can be of a type that already stands there, not another war.
  expect(within(block()).getAllByRole("option").map((o) => o.textContent)).toEqual(["Free FerrymenRealm", "The LanternRealm", "New Realm “Free”"]);
  fireEvent.keyDown(who, { key: "Enter" });
  await settle(60);
  expect(sent("add_relationship")).toEqual([{ timeline: "canon", entry: "war", kind: "fight", inverse: true, other: "ferry" }]);
  expect(stored()[1].of).toEqual(["vail", "gone", "new"]);
  expect(people()[1]).toContain("Free Ferrymen");
  // Ready for the next one.
  expect(document.activeElement).toBe(within(block()).getByRole("combobox"));
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  await settle();
  expect(document.activeElement).toBe(button("Add to Fighters, The League"));
});

test("someone_who_waits_is_placed_not_added_a_second_time", async () => {
  await open();
  await click(button("Edit"));
  await click(button("Add to Fighters, The Crown"));
  await type(within(block()).getByRole("combobox"), "Lantern");
  await act(async () => void fireEvent.mouseDown(within(block()).getByRole("option", { name: /^The Lantern/ })));
  await settle(60);
  expect(sent("add_relationship")).toEqual([]);
  expect(stored()[0].of).toEqual(["crown", "salt", "lantern"]);
});

test("if_the_second_save_fails_the_new_one_is_not_lost", async () => {
  await open();
  await click(button("Edit"));
  await click(button("Add to Fighters, The Crown"));
  await type(within(block()).getByRole("combobox"), "Free");
  instead = (cmd) => (cmd === "update_entry" ? Promise.reject({ kind: "Stale", message: "Not now" }) : undefined);
  fireEvent.keyDown(within(block()).getByRole("combobox"), { key: "Enter" });
  await settle(60);
  expect(document.body.textContent).toContain("Not now");
  cleanup();
  instead = () => undefined;
  await open();
  expect(names(block().querySelector(".unsided"))).toEqual(["Free Ferrymen", "The Lantern"]);
});

test("words_typed_while_someone_is_being_added_stay", async () => {
  await open();
  await click(button("Edit"));
  await click(button("Add to Fighters, The Crown"));
  await type(within(block()).getByRole("combobox"), "Free");
  let answer = () => {};
  instead = (cmd) => (cmd === "add_relationship" ? new Promise((r) => (answer = () => (ties.push(tie("new", "Free Ferrymen")), r(ties.at(-1))))) : undefined);
  fireEvent.keyDown(within(block()).getByRole("combobox"), { key: "Enter" });
  await settle();
  fireEvent.change(screen.getByLabelText("Strength: The League"), { target: { value: "9,000" } });
  answer();
  await settle(60);
  expect(stored()).toMatchObject([{ of: ["crown", "salt", "new"] }, { text: { s: "9,000" } }]);
});

test("people_change_sides_by_buttons_and_by_the_menu_and_the_focus_stays_near", async () => {
  await open();
  await click(button("Edit"));
  await click(button("Put The Lantern on: The League"));
  expect(stored()[1].of).toEqual(["vail", "gone", "lantern"]);
  expect(block().contains(document.activeElement)).toBe(true);
  await click(button("What can be done with Orrenmark"));
  const items = screen.getAllByRole("menuitem").map((i) => i.textContent);
  for (const label of ["Open Orrenmark", "Move to the side “The League”", "Take off this side", "Edit this relationship…", "Remove this relationship", "Edit the kind “fight”"]) expect(items.some((i) => i!.includes(label)), label).toBe(true);
  await choose(/Take off this side/);
  expect(stored().map((s: { of: string[] }) => s.of)).toEqual([["salt"], ["vail", "gone", "lantern"]]);
  expect(document.activeElement).toBe(button("Add to Fighters, The Crown"));
  expect(names(block().querySelector(".unsided"))).toEqual(["Orrenmarkyear 1012 to year 1016"].map((n) => expect.stringContaining(n.slice(0, 9))));
  // Removed altogether, the focus isn't taken down to the list under the text.
  await click(button("What can be done with Saltmere"));
  await choose(/Remove this relationship/);
  await settle(60);
  expect(sent("remove_relationship")).toMatchObject([{ id: "salt" }]);
  expect(block().contains(document.activeElement)).toBe(true);
  expect(stored()[0].of).toEqual(["salt"]);
});

test("sides_are_named_added_moved_and_removed", async () => {
  war.attributes = "{}";
  await open();
  await click(button("Edit"));
  // Two boxes wait; nothing is stored until something is said.
  expect(screen.getAllByLabelText(/^Name of side/)).toHaveLength(2);
  expect(sent("update_entry")).toEqual([]);
  fireEvent.change(screen.getByLabelText("Name of side 1"), { target: { value: "The Crown" } });
  await click(button("Add a side"));
  expect(document.activeElement).toBe(screen.getByLabelText("Name of side 3"));
  await click(button("Add a side"));
  expect(screen.queryByRole("button", { name: "Add a side" })).toBeNull();
  expect(stored().map((s: { name: string }) => s.name)).toEqual(["The Crown", "", "", ""]);
  await click(button("Put The Lantern on: The Crown"));
  await click(button("What can be done with The Crown"));
  await choose(/Move to the right/);
  expect(stored().map((s: { name: string }) => s.name)).toEqual(["", "The Crown", "", ""]);
  await click(button("What can be done with The Crown"));
  await choose(/Remove the side “The Crown”/);
  expect(stored()).toHaveLength(3);
  expect(names(block().querySelector(".unsided"))).toContain("The Lantern");
  expect(document.body.textContent).toContain("Removed the side “The Crown”");
  await click(button("Done"));
  // The menu of a name in the text of the page.
  expect(menu(block().querySelector(".side-names [data-picture]")!)).toEqual(expect.arrayContaining(["Rename this side", "Move to the right", "Add a side"]));
  await choose(/Rename this side/);
  expect(document.activeElement).toBe(screen.getByLabelText("Name of side 1"));
});

test("what_cannot_be_read_is_shown_and_kept_until_the_author_says_so", async () => {
  war.attributes = '{"sides":[{"name":"The Crown","of":"everyone"}]}';
  await open();
  expect(block().textContent).toContain('[{"name":"The Crown","of":"everyone"}]');
  await click(button("Edit"));
  expect(screen.queryByLabelText("Name of side 1")).toBeNull();
  expect(sent("update_entry")).toEqual([]);
  await click(button("Delete this and start again"));
  expect(screen.getByLabelText("Name of side 1")).toBeTruthy();
});

test("forty_people_are_counted_until_asked_for", async () => {
  ties = Array.from({ length: 40 }, (_, i) => tie(`t${i}`, `Realm ${String(i).padStart(2, "0")}`));
  war.attributes = JSON.stringify({ sides: [{ name: "All", of: ties.map((t) => t.id) }, { name: "Nobody" }] });
  await open();
  expect(people()[0]).toHaveLength(12);
  await click(button("Show 28 more: All"));
  await settle(40);
  expect(people()[0]).toHaveLength(40);
  expect(document.activeElement!.textContent).toBe("Realm 12");
  cleanup();
  // While editing none hides, or someone just added would.
  await open();
  await click(button("Edit"));
  expect(people()[0]).toHaveLength(40);
});

test("relationships_of_a_kind_are_a_row_that_can_be_added_to", async () => {
  fields = [field("wars", { label: "Fought by", kind: "relationships", from: { kind: "fight", inverse: true } }), field("close", { label: "Near", kind: "relationships", from: { kind: "near", inverse: true } })];
  ties = [tie("crown", "Orrenmark", [1012, 1016], { claimed_by: { id: "x", name: "Oren", type_name: "Realm", archived: false } }), tie("salt", "Saltmere", null, { removed: true }), tie("weir", "Weir", null, { kind: "near", inverse: false })];
  war.attributes = "{}";
  await open();
  const box = within(document.querySelector<HTMLElement>(".fact-box")!);
  expect([...document.querySelectorAll(".fact-box dt")].map((d) => d.textContent)).toEqual(["Fought by", "Near"]);
  expect(names(document.querySelector(".tie-row"))).toEqual(["Orrenmark year 1012 to year 1016 Claimed by Oren."]);
  // The same from both sides: whichever end was meant.
  expect(names(document.querySelectorAll(".tie-row")[1])).toEqual(["Weir"]);
  await click(button("Edit"));
  await click(box.getByRole("button", { name: "Add to Fought by" }));
  await type(box.getByRole("combobox"), "Free");
  fireEvent.keyDown(box.getByRole("combobox"), { key: "Enter" });
  await settle(60);
  expect(sent("add_relationship")).toHaveLength(1);
  expect(sent("update_entry")).toEqual([]);
  expect(names(document.querySelector(".tie-row"))).toContain("Free Ferrymen");
});

test("an_empty_side_that_would_come_back_cannot_be_removed", async () => {
  war.attributes = JSON.stringify({ sides: [{ name: "The Crown", of: [], text: {} }, { name: "", of: [], text: {} }] });
  await open();
  await click(button("Edit"));
  const item = (name: RegExp) => screen.getByRole("menuitem", { name });
  await click(button("What can be done with Side 2"));
  expect(item(/Remove the side/).getAttribute("aria-disabled") ?? String((item(/Remove the side/) as HTMLButtonElement).disabled)).toBe("true");
  fireEvent.click(item(/Remove the side/));
  await settle();
  expect(sent("update_entry")).toEqual([]);
  expect(document.body.textContent).not.toContain("Removed the side");
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  await settle();
  // The other one says something, so it can go.
  await click(button("What can be done with The Crown"));
  await choose(/Remove the side/);
  expect(document.body.textContent).toContain("Removed the side “The Crown”");
});

test("leaving_the_view_while_someone_is_added_loses_only_the_place", async () => {
  await open();
  await click(button("Edit"));
  await click(button("Add to Fighters, The Crown"));
  await type(within(block()).getByRole("combobox"), "Free");
  let answer = () => {};
  instead = (cmd) => (cmd === "add_relationship" ? new Promise((r) => (answer = () => (ties.push(tie("new", "Free Ferrymen")), r(ties.at(-1))))) : undefined);
  fireEvent.keyDown(within(block()).getByRole("combobox"), { key: "Enter" });
  await settle();
  await click(screen.getByRole("button", { name: "Facts" }));
  answer();
  await settle(60);
  expect(names(block().querySelector(".unsided"))).toContain("Free Ferrymen");
  expect(sent("relationships").length).toBeGreaterThan(1);
});

const options = () => within(block()).getAllByRole("option");
test("enter_never_makes_an_entry_of_a_type_nobody_chose", async () => {
  ties = [];
  await open();
  await click(button("Edit"));
  await click(button("Add to Fighters, The Crown"));
  const who = within(block()).getByRole("combobox");
  instead = (cmd) => (cmd === "find_entries" ? [] : undefined);
  await type(who, "Nobody");
  expect(options().map((o) => o.textContent)).toEqual(["New Wars “Nobody”", "New Realm “Nobody”"]);
  expect(options().map((o) => o.getAttribute("aria-selected"))).toEqual(["false", "false"]);
  fireEvent.keyDown(who, { key: "Enter" });
  await settle();
  expect(sent("create_entry")).toEqual([]);
  fireEvent.keyDown(who, { key: "ArrowUp" });
  expect(options().map((o) => o.getAttribute("aria-selected"))).toEqual(["false", "true"]);
});

test("a_new_one_is_of_a_type_the_kind_has_elsewhere", async () => {
  ties = [];
  const end = (type_name: string) => ({ id: type_name, name: type_name, type_name, archived: false });
  instead = (cmd) => (cmd === "find_entries" ? [] : cmd === "relationships_of_kind" ? [{ source: end("Realm"), target: end("Wars"), forward: "", inverse: "" }] : undefined);
  await open();
  await click(button("Edit"));
  await click(button("Add to Fighters, The Crown"));
  await type(within(block()).getByRole("combobox"), "Nobody");
  expect(options().map((o) => [o.textContent, o.getAttribute("aria-selected")])).toEqual([["New Realm “Nobody”", "true"]]);
});

test("whoever_stands_on_the_side_already_is_said_and_can_be_added_again", async () => {
  await open();
  await click(button("Edit"));
  instead = (cmd) => (cmd === "find_entries" ? [{ id: "e-crown", name: "Orrenmark", type_name: "Realm", summary: "", aliases: [] }] : undefined);
  await click(button("Add to Fighters, The League"));
  await type(within(block()).getByRole("combobox"), "Orr");
  expect(options()[0].textContent).toBe("OrrenmarkRealm");
  fireEvent.keyDown(within(block()).getByRole("combobox"), { key: "Escape" });
  fireEvent.keyDown(within(block()).getByRole("combobox"), { key: "Escape" });
  await settle();
  await click(button("Add to Fighters, The Crown"));
  // It opens right under the side it adds to.
  expect(block().querySelector(".side-add")!.closest("[data-cell]")!.previousElementSibling).toBe(cells()[0]);
  await type(within(block()).getByRole("combobox"), "Orr");
  expect(options()[0].textContent).toBe("OrrenmarkRealm, already on this side");
  fireEvent.keyDown(within(block()).getByRole("combobox"), { key: "Enter" });
  await settle(60);
  expect(sent("add_relationship")).toHaveLength(1);
});

test("two_ends_of_a_kind_that_lost_its_direction_are_one_line", async () => {
  sidesField.parts!.push({ id: "o", label: "Others", from: { kind: "fight", inverse: false }, by_dates: false });
  kinds[0].directed = false;
  try {
    const twice = vi.spyOn(console, "error");
    await open();
    expect([...block().querySelectorAll("h4")].map((h) => h.textContent)).toEqual(["Fighters", "Strength", "Also took part"]);
    expect(names(block().querySelector(".unsided"))).toEqual(["The Lantern Fighters"]);
    expect(twice).not.toHaveBeenCalled();
    await click(button("Edit"));
    expect(block().textContent).toContain("“Fighters” already takes these relationships");
    expect(screen.queryByRole("button", { name: "Add to Others, The Crown" })).toBeNull();
    fireEvent.contextMenu(within(screen.getByRole("navigation", { name: "Encyclopedia" })).getByRole("button", { name: /^Wars/ }));
    await choose(/Edit type/);
    await click(within(screen.getByRole("list", { name: "Fields" })).getByRole("button", { name: /^Sides/ }));
    expect(document.querySelector(".side-parts")!.textContent).toContain("“Fighters” already takes these relationships");
    expect(screen.getByRole("list", { name: "Fields" }).textContent).toContain("Two lines take the same relationships");
  } finally {
    sidesField.parts!.pop();
    kinds[0].directed = true;
  }
});

test("a_kind_meant_for_a_type_far_above_fits", async () => {
  kinds[1].allowed_source_types = kinds[1].allowed_target_types = ["conflict"];
  instead = (cmd) => (cmd === "list_categories" ? [{ type_id: "conflict", key: "conflict", name: "Conflict", count: 0, parent_type_id: null }, { type_id: "strife", key: "strife", name: "Strife", count: 0, parent_type_id: "conflict" }, { type_id: "war", key: "war", name: "Wars", count: 1, parent_type_id: "strife" }]
    : cmd === "get_type" ? { id: "war", key: "war", name: "War", parent_type_id: "strife", schema_version: 1, fields, inherited: [], entry_count: 1, child_count: 0 } : undefined);
  try {
    render(<Workspace universe={vael} onClose={() => {}} />);
    await settle();
    fireEvent.contextMenu(within(screen.getByRole("navigation", { name: "Encyclopedia" })).getByRole("button", { name: /^Wars/ }));
    await choose(/Edit type/);
    await click(within(screen.getByRole("list", { name: "Fields" })).getByRole("button", { name: /^Sides/ }));
    expect(document.querySelector("optgroup")).toBeNull();
    expect(screen.getAllByRole("option", { name: "… ended it" })).toHaveLength(2);
  } finally {
    kinds[1].allowed_source_types = kinds[1].allowed_target_types = [];
  }
});

test("the_type_says_what_stands_on_each_side_in_plain_words", async () => {
  fields = [field("near", { label: "Near", kind: "relationships", from: { kind: "lost", inverse: true } })];
  await open();
  fireEvent.contextMenu(within(screen.getByRole("navigation", { name: "Encyclopedia" })).getByRole("button", { name: /^Wars/ }));
  await choose(/Edit type/);
  const list = within(screen.getByRole("list", { name: "Fields" }));
  expect(list.getByText("A kind that is gone")).toBeTruthy();
  await click(button("Add field"));
  await type(screen.getByLabelText("Field type"), "sides");
  expect(list.getByText("Sides")).toBeTruthy();
  const group = within(screen.getByRole("group", { name: "What stands on each side?" }));
  const from = group.getByLabelText("What stands in line 1") as HTMLSelectElement;
  expect([...from.options].map((o) => o.textContent)).toEqual(["Written by hand", "… fought in it", "… was fought by it", "… ended it", "… was ended by it", "… is near it"]);
  await type(group.getByLabelText("Name of line 1"), "Fighters");
  await type(from, "fight true");
  fireEvent.click(group.getByLabelText("under their years"));
  await click(group.getByRole("button", { name: "Add a line" }));
  expect(document.activeElement).toBe(group.getByLabelText("Name of line 2"));
  await type(group.getByLabelText("Name of line 2"), "Strength");
  // The same people can't stand in two lines.
  expect([...(group.getByLabelText("What stands in line 2") as HTMLSelectElement).options].find((o) => o.textContent === "… fought in it")!.disabled).toBe(true);
  // The preview is the real thing, with a real entry.
  expect([...block().querySelectorAll(".unsided li, .side-row li")].length).toBe(4);
  await click(button("Review and apply"));
  const made = (sent("preview_type_change").at(-1) as { fields: FieldDef[] }).fields[1];
  expect(made).toMatchObject({ key: "sides", label: "Sides", kind: "sides", parts: [{ label: "Fighters", from: { kind: "fight", inverse: true }, by_dates: true }, { label: "Strength", by_dates: false }] });
});

test("the_history_tells_sides_by_names", () => {
  const value = JSON.parse(war.attributes as string).sides;
  expect(sidesInWords(sidesField, value, ties, kinds)).toBe("The Crown (Fighters: Orrenmark, Saltmere; Strength: 22,000) · The League (Fighters: House Vail; someone who is no longer here)");
  expect(sidesInWords(sidesField, "odd", ties, kinds)).toBe("odd");
  // Missing in both versions it is no difference; missing in one, or elsewhere, it is.
  expect(sidesInWords(sidesField, value, ties, kinds, value)).not.toContain("no longer here");
  expect(sidesInWords(sidesField, value, ties, kinds, [value[1], value[0]])).toContain("no longer here");
});

test("a_screen_reader_can_use_it", async () => {
  await open();
  const check = async () => (await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } })).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html).join(" | ")}`);
  expect(await check()).toEqual([]);
  await click(button("Edit"));
  await click(button("Add to Fighters, The Crown"));
  expect(await check()).toEqual([]);
});

test("relationships stand in the order of their exact start and end, also where a number would be rounded", () => {
  const far = (exact: string) => ({ at: 9_000_000_000, year: "9000000000", exact });
  const lines = [
    tie("open", "Anna", null, { from_lo: far("b") }),
    tie("late", "Bea", null, { from_lo: far("b"), to_lo: far("d") }),
    tie("soon", "Cid", null, { from_lo: far("b"), to_lo: far("c") }),
    tie("first", "Dora", null, { from_lo: far("a") }),
    tie("none", "Eve"),
  ];
  expect(taken({ kind: "fight", inverse: true }, lines, kinds).map((r) => r.id)).toEqual(["none", "first", "soon", "late", "open"]);
});
