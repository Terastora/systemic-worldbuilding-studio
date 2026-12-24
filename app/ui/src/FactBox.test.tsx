import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { Editor } from "@tiptap/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Attachment, FieldDef } from "./api";
import { entityHref } from "./markdown";
import "./testing";
import TypeEditor, { fieldsOf, linesOf } from "./TypeEditor";
import Workspace from "./Workspace";

// The fact box: pictures, their caption, and the facts under headings (the design's step 6).
const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 12, created_at: "2026-12-21T00:00:00Z", archived: false };
const field = (key: string, group = "", more: Partial<FieldDef> = {}): FieldDef => ({ id: `f-${key}`, key, label: key[0].toUpperCase() + key.slice(1), kind: "text", required: false, indexed: false, min: null, max: null, pattern: null, options: [], target_type: null, ...(group && { group }), ...more });
const picture = (n: number, in_box = true, more: Partial<Attachment> = {}): Attachment => ({ sha256: `p${n}`, name: `p${n}.png`, caption: `Picture ${n}`, picture: true, kind: "PNG", bytes: 9, width: 600, height: 400, in_box, framing: {}, ...more });
const target = (id: string, name: string) => ({ id, name, type_name: "Place", summary: "", aliases: [] });
let war: Record<string, unknown> & { attachments: Attachment[]; attributes: string };
let type: { inherited: FieldDef[]; fields: FieldDef[] };
let pictures: Record<string, string>;
beforeEach(() => {
  localStorage.clear();
  localStorage.setItem("sws.contents", "hidden");
  pictures = {};
  type = {
    inherited: [field("place", "The war", { kind: "reference" }), field("cause")],
    fields: [field("result", "The war", { kind: "rich_text" }), field("dead", "Losses", { kind: "number" }), field("allies", "Losses", { kind: "reference_list" })],
  };
  war = {
    id: "war", type_id: "war", type_name: "War", name: "The Two Fords", summary: "", body_md: "It began.", canon_status: "canon", canon_label: "Canon",
    attributes: JSON.stringify({ place: "ford", cause: "Tolls", result: `- Peace at [Weir](${entityHref("weir")})\n- **Tolls** end`, dead: 900, allies: ["ash", "lost"], old: "kept" }),
    dates_meta: '{"from":{"entered":"year 1014"}}', dates_unread: [], linked_from: [], links: [target("ford", "Upper Ford"), target("weir", "Weir")], archived_links: [target("ash", "House Ash")],
    box_caption: "", sources: "", author_notes: "", archived: false, own_version: true, aliases: [], tags: [], calculated: [], attachments: [],
  };
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: { list?: Attachment[]; patch?: object } = {}) => {
    if (cmd === "set_attachments") return (war.attachments = args.list!.map((x) => ({ ...war.attachments.find((y) => y.sha256 === x.sha256)!, ...x })));
    if (cmd === "update_entry") return { entry: (war = { ...war, ...args.patch }), problems: [] };
    return {
      preview_type_change: [], list_timelines: [{ id: "canon", name: "Canon", parent_id: null }], list_categories: [{ type_id: "war", key: "war", name: "Wars", count: 1, parent_type_id: null }],
      list_entries: [{ id: "war", name: "The Two Fords", summary: "", aliases: [] }], get_entry: war, list_pictures: pictures, relationships: [], relationship_types: [], calendar_year_days: 365,
      get_type: { id: "war", key: "war", name: "War", parent_type_id: "conflict", schema_version: 1, fields: type.fields, inherited: type.inherited.map((f) => ({ from_type_id: "conflict", from_type_name: "Conflict", field: f })), entry_count: 1, child_count: 0 },
    }[cmd];
  });
});
afterEach(() => (cleanup(), vi.unstubAllGlobals()));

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
const box = () => document.querySelector<HTMLElement>(".fact-box")!;
const rows = (group: Element) => [...group.querySelectorAll("dl > div")].map((r) => r.querySelector("dt")!.textContent);
const groups = () => [...box().querySelectorAll(".fact-group")].map((g) => [g.querySelector("h3")?.textContent ?? "", ...rows(g)]);
const shown = () => [...box().querySelectorAll(".look")].map((b) => b.getAttribute("aria-label")!.replace("View large: ", ""));
const menu = (on: Element) => (fireEvent.contextMenu(on), screen.getAllByRole("menuitem").map((i) => i.childNodes[2]?.textContent ?? i.textContent!.trim()));
const choose = async (name: string | RegExp) => click(screen.getByRole("menuitem", { name }));
const sent = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);

test("fields_stand_under_their_headings_and_a_child_type_goes_on_with_its_parents", async () => {
  await open();
  expect(box().closest("aside")).toBeTruthy();
  expect(box().querySelector("h2")!.textContent).toBe("War The Two Fords");
  expect(groups()).toEqual([["", "From", "Cause", "old"], ["The war", "Place", "Result"], ["Losses", "Dead", "Allies"]]);
});

test("a_link_says_what_it_leads_to_never_an_id", async () => {
  pictures = { "entry:ford": "sha" };
  await open();
  const row = (label: string) => within(box()).getByText(label).closest("div")!.querySelector("dd")!;
  expect(row("Place").querySelector(".seal")).toBeTruthy();
  expect([...row("Allies").children].map((x) => x.textContent)).toEqual(["House Ash archived", "An entry that is archived, deleted or not part of this timeline"]);
  expect(row("Allies").querySelector(".seal")).toBeNull();
  await click(button("House Ash archived"));
  expect(sent("get_entry").at(-1)).toMatchObject({ id: "ash" });
});

test("several_lines_are_read_as_formatted_text_and_their_links_open", async () => {
  await open();
  expect([...box().querySelectorAll(".doc li")].map((l) => l.textContent)).toEqual(["Peace at Weir", "Tolls end"]);
  expect(box().querySelector("strong")!.textContent).toBe("Tolls");
  await click(box().querySelector<HTMLElement>(".doc [data-href]")!);
  expect(sent("get_entry").at(-1)).toMatchObject({ id: "weir" });
});

test("many_rows_are_folded_but_not_in_the_facts_nor_while_editing", async () => {
  type.fields = Array.from({ length: 60 }, (_, i) => field(`x${i}`, i < 30 ? "One" : "Two"));
  war.attributes = JSON.stringify(Object.fromEntries(type.fields.map((f) => [f.key, "a"])));
  await open();
  expect(groups().map((g) => [g[0].trim(), g.length - 1])).toEqual([["One 30 rows", 0], ["Two 30 rows", 0]].map(([h, n], i) => (i ? [h, n] : ["One", 31])));
  await click(button(/^Two/));
  expect(button(/^Two/).getAttribute("aria-expanded")).toBe("true");
  expect(groups()[1].length).toBe(31);
  await click(button("Edit"));
  expect(box().querySelectorAll("dl input").length).toBe(63);
  await click(button("Done"));
  await click(button("Facts"));
  expect(box().closest(".facts-sheet")).toBeTruthy();
  expect(groups().map((g) => g.length)).toEqual([32, 31]);
});

test("the_chosen_pictures_stand_in_it_or_else_the_entrys_own_or_none", async () => {
  await open();
  expect(box().querySelector(".fact-look")).toBeNull();
  cleanup();
  pictures = { "entry:war": "p1" };
  war.attachments = [picture(1, false), picture(2, false)];
  await open();
  expect(shown()).toEqual(["The Two Fords"]);
  expect(menu(box().querySelector(".look")!)).toContain("View its picture large");
  cleanup();
  war.attachments = [picture(1), picture(2, false), picture(3)];
  await open();
  expect(shown()).toEqual(["Picture 1", "Picture 3"]);
  // Without a caption of its own it has the pictures'.
  expect(box().querySelector(".fact-caption")!.textContent).toBe("Picture 1 · Picture 3");
  await click(box().querySelectorAll<HTMLElement>(".look")[1]);
  expect(screen.getByRole("dialog").textContent).toContain("Picture 3");
});

test("a_right_click_in_the_box_lists_everything_and_moves_among_its_pictures", async () => {
  war.attachments = [picture(1), picture(2, false), picture(3)];
  await open();
  const last = () => box().querySelectorAll(".look")[1];
  expect(menu(last()).map((l) => l.trim())).toEqual(["View large", "Save a copy", "Take out of the fact box", "Adjust position…", "Edit caption", "Place in the text", "Use as the entry's picture", "Use as background", "Move earlier", "Move later", "Remove from this entry"]);
  await choose(/^Move earlier/);
  await settle(600);
  expect(shown()).toEqual(["Picture 3", "Picture 1"]);
  expect(document.activeElement).toBe(box().querySelector(".look"));
  fireEvent.keyDown(document.activeElement!, { key: "ArrowRight", ctrlKey: true });
  expect(shown()).toEqual(["Picture 1", "Picture 3"]);
  menu(box().querySelector(".look")!);
  await choose("Take out of the fact box");
  await settle(600);
  expect(sent("set_attachments").at(-1).list.filter((a: Attachment) => a.in_box).map((a: Attachment) => a.sha256)).toEqual(["p3"]);
  expect(document.activeElement).toBe(box().querySelector(".look"));
});

test("six_fit_and_the_gallery_says_which_are_in_it", async () => {
  war.attachments = [1, 2, 3, 4, 5, 6, 7].map((n) => picture(n, n < 7));
  await open();
  await click(button("Edit"));
  const seventh = () => button("In the fact box: Picture 7");
  expect(seventh().textContent!.trim()).toBe("Fact box");
  expect(button("In the fact box: Picture 1").textContent!.trim()).toBe("In the fact box");
  expect(seventh().getAttribute("aria-disabled")).toBe("true");
  await click(seventh());
  expect(shown().length).toBe(6);
  await click(button("In the fact box: Picture 1"));
  await click(seventh());
  expect(shown()).toEqual([2, 3, 4, 5, 6, 7].map((n) => `Picture ${n}`));
});

test("a_position_is_kept_with_the_entry", async () => {
  war.attachments = [picture(1, true, { framing: { all: [0.5, 0.2, 2] } })];
  vi.stubGlobal("createImageBitmap", async () => ({ width: 600, height: 400, close: () => {} }));
  vi.stubGlobal("ResizeObserver", class { constructor(readonly told: (all: unknown[]) => void) {} observe = () => void setTimeout(() => this.told([{ contentRect: { width: 420, height: 280 } }])); unobserve() {} disconnect() {} });
  vi.stubGlobal("ImageData", class {});
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(new Proxy({}, { get: () => () => ({ addColorStop() {} }), set: () => true }) as never);
  await open();
  menu(box().querySelector(".look")!);
  await choose("Adjust position…");
  const dialog = within(screen.getByRole("dialog", { name: "Adjust Picture 1 in the fact box" }));
  await settle(50);
  await click(dialog.getByRole("button", { name: "Larger" }));
  await click(dialog.getByRole("button", { name: "Save" }));
  expect(sent("set_attachments").at(-1).list[0].framing).toEqual({ all: [0.5, 0.2, 2.2] });
});

test("the_caption_and_several_lines_are_written_as_formatted_text", async () => {
  war.attachments = [picture(1)];
  await open();
  await click(button("Edit"));
  const write = (name: string, md: string) => {
    const at = within(box()).getByRole("textbox", { name }) as unknown as { editor: Editor };
    act(() => void at.editor.chain().selectAll().insertContent(md).run());
  };
  write("Caption of the fact box", "The lower ford");
  write("Result", "Nobody won");
  await settle(700);
  expect(sent("update_entry").at(-1).patch).toMatchObject({ box_caption: "The lower ford" });
  expect(JSON.parse(war.attributes).result).toBe("Nobody won");
  // The article is still the only text the contents and the tools are about.
  expect(document.querySelectorAll(".editor-bar").length).toBe(1);
  await click(button("Done"));
  expect(box().querySelector(".fact-caption")!.textContent).toBe("The lower ford");
});

test("an_archived_choice_can_be_seen_and_taken_away", async () => {
  type.fields.push(field("home", "Losses", { kind: "reference" }));
  war.attributes = JSON.stringify({ home: "ash", allies: ["ash", "lost"] });
  await open();
  await click(button("Edit"));
  expect(screen.getByLabelText<HTMLSelectElement>("Home").selectedOptions[0].textContent).toBe("House Ash (archived)");
  await click(button("Remove House Ash (archived)"));
  await click(button("Remove An entry that is archived, deleted or not part of this timeline"));
  await settle(600);
  expect(JSON.parse(war.attributes).allies ?? []).toEqual([]);
});

test("on_a_narrow_window_it_stands_over_the_text_without_the_name", async () => {
  vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("999px"), addEventListener() {}, removeEventListener() {} }));
  await open();
  expect(box().closest("aside")).toBeNull();
  expect(box().querySelector("h2")).toBeNull();
  expect(box().compareDocumentPosition(document.querySelector(".entry-cols")!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(within(screen.getByRole("complementary", { name: "Details" })).queryByText("Cause")).toBeNull();
  await click(button("Hide details panel"));
  expect(box()).toBeNull();
});

test("headings_are_lines_of_the_list_and_fields_belong_to_the_one_above", () => {
  const fields = [field("a", "One"), field("b"), field("c", "Two"), field("d", "One")];
  const lines = linesOf(fields);
  expect(lines.map((l) => ("heading" in l ? `# ${l.heading}` : l.key))).toEqual(["b", "# One", "a", "d", "# Two", "c"]);
  const of = (all: typeof lines) => fieldsOf(all).map((f) => `${f.key} ${f.group ?? ""}`.trim());
  expect(of(lines)).toEqual(["b", "a One", "d One", "c Two"]);
  // Without its heading a field goes to the one above; a heading without a name counts for nothing.
  expect(of(lines.filter((l) => !("heading" in l && l.heading === "Two")))).toEqual(["b", "a One", "d One", "c One"]);
  expect(of(lines.map((l) => ("heading" in l && l.heading === "Two" ? { ...l, heading: " " } : l)))).toEqual(["b", "a One", "d One", "c One"]);
});

test("a_heading_is_added_named_and_moved_in_the_type", async () => {
  type.fields = [field("dead"), field("wounded")];
  render(<TypeEditor typeId="war" timeline="canon" types={[]} onChanged={() => {}} onDeleted={() => {}} />);
  await settle();
  const list = within(screen.getByRole("list", { name: "Fields" }));
  expect(list.getByText("The war").closest("li")!.className).toContain("locked");
  await click(button("Add heading"));
  expect(list.getByText("Not kept until it has a name and a field under it")).toBeTruthy();
  expect(button("Review and apply").getAttribute("aria-disabled")).toBe("true");
  fireEvent.change(screen.getByLabelText("Heading"), { target: { value: "Losses" } });
  await click(button("Move Losses up"));
  expect(list.queryByText(/^Not kept/)).toBeNull();
  const preview = screen.getByRole("complementary", { name: "Preview" });
  expect([...preview.querySelectorAll(".fact-group")].map((g) => [g.querySelector("h3")?.textContent ?? "", ...rows(g)])).toEqual([["", "Cause", "Dead"], ["The war", "Place"], ["Losses", "Wounded"]]);
  await click(button("Review and apply"));
  expect(sent("preview_type_change")[0].fields.map((f: FieldDef) => f.group ?? "")).toEqual(["", "Losses"]);
});

const editing = async () => (await open(), await click(button("Edit")));
const lines = () => within(box()).getByRole<HTMLElement>("textbox", { name: "Result" });
const typeAtEnd = (text: string) => act(() => void (lines() as unknown as { editor: Editor }).editor.chain().focus("end").insertContent(text).run());
const result = () => JSON.parse(sent("update_entry").at(-1).patch.attributes).result;

test("single_line_breaks_are_shown_and_kept", async () => {
  war.attributes = JSON.stringify({ result: "Born in Vail.\nKing from 1014.\nDied at sea." });
  await editing();
  expect(lines().querySelectorAll("p br").length).toBe(2);
  typeAtEnd("!");
  await settle(700);
  expect(result()).toBe("Born in Vail.\nKing from 1014.\nDied at sea.!");
});

test("what_formatting_cannot_hold_stays_plain_text", async () => {
  war.attributes = JSON.stringify({ result: "Father: <unknown>, see notes\nRank: <none>" });
  await open();
  const row = () => within(box()).getByText("Result").closest("div")!.querySelector("dd")!;
  expect(row().textContent).toBe("Father: <unknown>, see notes\nRank: <none>");
  await click(button("Edit"));
  expect(lines().tagName).toBe("TEXTAREA");
  fireEvent.change(lines(), { target: { value: "Father: <unknown>" } });
  await settle(700);
  expect(result()).toBe("Father: <unknown>");
});

test("a_pasted_picture_does_not_get_into_a_field", async () => {
  war.attributes = JSON.stringify({ result: "One" });
  await editing();
  typeAtEnd(`<p>Two</p><figure data-asset="${"a".repeat(64)}" data-alt="x"></figure>`);
  await settle(700);
  expect(result()).toContain("Two");
  expect(result()).not.toContain("swu://asset");
});

test("a_group_with_a_problem_is_not_folded", async () => {
  type.fields = Array.from({ length: 60 }, (_, i) => field(`x${i}`, i < 20 ? "One" : i < 40 ? "Two" : "Three"));
  war.attributes = JSON.stringify(Object.fromEntries(type.fields.map((f) => [f.key, "a"])));
  await editing();
  const base = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: object) => (cmd === "update_entry" ? { ...(await base(cmd, args)), problems: [{ key: "x45", message: "Too short" }] } : base(cmd, args)));
  fireEvent.change(screen.getByLabelText("X45"), { target: { value: "b" } });
  await settle(700);
  await click(button("Done"));
  expect(button(/^Two/).getAttribute("aria-expanded")).toBe("false");
  expect(button(/^Three/).getAttribute("aria-expanded")).toBe("true");
  expect(box().textContent).toContain("Too short");
});

test("a_new_name_reaches_links_in_a_field_that_is_being_typed_in", async () => {
  const self = `[The Two Fords](${entityHref("war")})`;
  war.attributes = JSON.stringify({ result: self });
  war.box_caption = self;
  await editing();
  const base = invoke.getMockImplementation()!;
  let answer = () => {};
  invoke.mockImplementation((cmd: string, args: { patch?: { name?: string } }) => (cmd === "update_entry" && args.patch?.name ? new Promise((r) => (answer = () => r(base(cmd, args)))) : base(cmd, args)));
  const name = screen.getByRole("textbox", { name: "Name" });
  fireEvent.change(name, { target: { value: 'The "Two" Wars' } });
  fireEvent.blur(name);
  await settle();
  typeAtEnd(" more");
  answer();
  await settle(700);
  expect(result()).toBe(`[The "Two" Wars](${entityHref("war")}) more`);
  expect(lines().textContent).toBe('The "Two" Wars more');
});

test("an_inherited_heading_has_a_menu_too", async () => {
  const onEditType = vi.fn();
  const menu = { current: null as ((id: string) => { label: string; run: () => void }[][]) | null };
  render(<TypeEditor typeId="war" timeline="canon" types={[]} onChanged={() => {}} onDeleted={() => {}} menu={menu as never} onEditType={onEditType} />);
  await settle();
  const at = within(screen.getByRole("list", { name: "Fields" })).getAllByText("The war")[0].closest("li")!;
  expect(at.dataset.name).toBe("The war");
  const items = menu.current!(at.dataset.picture!.replace("field:", "")).flat();
  expect(items.map((i) => i.label)).toEqual(["Edit it in Conflict", "Add field", "Add a calculated field", "Add heading"]);
  items[0].run();
  expect(onEditType).toHaveBeenCalledWith("conflict", "Conflict", "f-place");
});
