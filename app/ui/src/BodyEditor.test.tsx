import { completionStatus, currentCompletions, startCompletion } from "@codemirror/autocomplete";
import { EditorView } from "@codemirror/view";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Entry } from "./bindings/Entry";
import type { LinkTarget } from "./bindings/LinkTarget";
import type { UniverseInfo } from "./bindings/UniverseInfo";
import { bodyEditor, press, type, typeBody } from "./testing";
import Workspace from "./Workspace";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael: UniverseInfo = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 3, created_at: "", archived: false };
const target = (id: string, name: string, extra: Partial<LinkTarget> = {}): LinkTarget => ({ id, name, summary: "", type_name: "Places", aliases: [], ...extra });
const salt = target("salt", "Saltmarch", { summary: "Harbour towns" });
const tide = target("tide", "Tide Council", { type_name: "Factions", aliases: ["The Nine"] });
let ilse: Entry;
let calls: string[];
let saved: Record<string, string>[];
let n = 0;

/** Opens an entry with this text; each test gets its own id, since the Markdown choice is remembered per entry. */
async function open(body: string, links: LinkTarget[] = [salt]) {
  ilse = {
    id: `ilse${n++}`, type_id: "person", type_name: "Characters", name: "Ilse Varn", summary: "", body_md: body, canon_status: "canon", canon_label: "Canon",
    attributes: "{}", dates_meta: "{}", dates_unread: [], linked_from: [], archived_links: [], box_caption: "", sources: "", author_notes: "", links, archived: false, own_version: true, aliases: [], tags: [], attachments: [], calculated: [],
  };
  render(<Workspace universe={vael} onClose={() => {}} />);
  const sidebar = screen.getByRole("navigation", { name: "Encyclopedia" });
  fireEvent.click(await within(sidebar).findByRole("button", { name: /^Characters/ }));
  fireEvent.click(await within(sidebar).findByRole("button", { name: "Ilse Varn" }));
  await screen.findByRole("heading", { name: "Ilse Varn" });
}
async function edit(body: string, links?: LinkTarget[]) {
  await open(body, links);
  fireEvent.click(screen.getByRole("button", { name: "Edit" }));
}
const cursor = (at: "end" | number) => act(() => void bodyEditor().commands.setTextSelection(at === "end" ? bodyEditor().state.doc.content.size - 1 : at));
const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const lastBody = () => vi.waitFor(() => expect(saved.length).toBeGreaterThan(0), { timeout: 2000 }).then(() => saved[saved.length - 1].body_md);
const option = (name: RegExp) => screen.findByRole("option", { name });

beforeEach(() => {
  calls = [];
  saved = [];
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: Record<string, unknown>) => {
    calls.push(cmd === "get_entry" ? `get ${args.id}` : cmd);
    if (cmd === "update_entry") {
      saved.push(args.patch as Record<string, string>);
      ilse = { ...ilse, ...(args.patch as object) };
      return { entry: ilse, problems: [] };
    }
    if (cmd === "find_entries") {
      const q = String(args.text).toLowerCase();
      return [salt, tide].filter((t) => [t.name, ...t.aliases].some((x) => x.toLowerCase().includes(q)));
    }
    const answers: Record<string, unknown> = {
      list_timelines: [{ id: "canon", name: "Canon", parent_id: null }],
      list_categories: [{ type_id: "person", key: "person", name: "Characters", count: 1 }],
      list_entries: [{ id: ilse.id, name: ilse.name, summary: "", aliases: [] }],
      get_entry: args?.id === ilse.id ? ilse : { ...ilse, id: args?.id, name: "Saltmarch", body_md: "", archived_links: [], box_caption: "", sources: "", author_notes: "", links: [] },
      list_link_targets: [],
      list_canon_statuses: [],
      calendar_year_days: 365,
    };
    return answers[cmd];
  });
});
afterEach(cleanup);

test("a_linked_word_opens_its_entry_and_back_returns", async () => {
  await open("Ruled [the coast](swu://entity/salt) **alone**.");
  const link = screen.getByRole("link", { name: "the coast" });
  expect(link.title).toBe("Saltmarch · Places\nHarbour towns");
  expect(document.querySelector(".doc strong")?.textContent).toBe("alone");
  fireEvent.click(link);
  expect(await screen.findByRole("heading", { name: "Saltmarch" })).toBeTruthy();
  click("Back");
  const again = await screen.findByRole("link", { name: "the coast" });
  fireEvent.keyDown(again, { key: "Enter" });
  expect(await screen.findByRole("heading", { name: "Saltmarch" })).toBeTruthy();
});

test("links_that_lead_nowhere_here_look_it_and_do_nothing", async () => {
  await open("[lost](swu://entity/gone) [web](https://example.org) [flood](swu://scenario/1/event/2)");
  expect(screen.queryByRole("link")).toBeNull();
  const lost = screen.getByText("lost");
  expect([lost.className, lost.title]).toEqual(["gone", "This entry is archived, deleted or not part of this timeline"]);
  expect([screen.getByText("web").className, screen.getByText("web").title]).toEqual(["web", "https://example.org"]);
  fireEvent.click(lost);
  fireEvent.click(screen.getByText("web"));
  expect(screen.getByRole("heading", { name: "Ilse Varn" })).toBeTruthy();
});

test("opening_editing_and_switching_modes_without_a_change_saves_nothing", async () => {
  const body = "Title\n===\n* a\n* b\n\n<div>x</div>\n\n__b__\n\n\n";
  await edit(body);
  click("Markdown");
  const source = await screen.findByLabelText("Body as Markdown");
  expect(EditorView.findFromDOM(source)!.state.doc.toString()).toBe(body);
  click("Visual");
  expect(screen.getByText("Kept exactly as written: edit it in Markdown")).toBeTruthy();
  click("Done");
  await new Promise((r) => setTimeout(r, 700));
  expect(saved).toEqual([]);
});

test("editing_visually_then_as_markdown_keeps_both_edits_and_the_rest", async () => {
  await edit("* a\n* b\n\nend");
  cursor("end");
  type("ing");
  expect(await lastBody()).toBe("* a\n* b\n\nending");
  click("Markdown");
  const view = EditorView.findFromDOM(await screen.findByLabelText("Body as Markdown"))!;
  act(() => view.dispatch({ changes: { from: 0, insert: "# T\n" } }));
  click("Visual");
  expect(bodyEditor().state.doc.child(0).type.name).toBe("heading");
  await vi.waitFor(() => expect(saved[saved.length - 1].body_md).toBe("# T\n* a\n* b\n\nending"), { timeout: 2000 });
});

test("markdown_typed_in_the_visual_editor_becomes_formatting", async () => {
  await edit("x");
  typeBody("a");
  cursor("end");
  press("Enter");
  type("## Reign");
  press("Enter");
  type("- one **two**");
  expect(await lastBody()).toBe("a\n\n## Reign\n\n- one **two**");
});

test("typing_a_checkbox_into_a_bullet_list_keeps_saving", async () => {
  await edit("start");
  cursor("end");
  press("Enter");
  type("- milk");
  press("Enter");
  type("[ ] todo");
  cursor(6);
  type(" IMPORTANT");
  click("Done");
  await vi.waitFor(() => expect(saved[saved.length - 1]?.body_md).toBe("start IMPORTANT\n\n- milk\n- \\[ \\] todo"), { timeout: 2000 });
});

test("keyboard_shortcuts_format_the_selection", async () => {
  await edit("word");
  act(() => void bodyEditor().commands.setTextSelection({ from: 1, to: 5 }));
  press("b", { ctrlKey: true });
  press("i", { ctrlKey: true });
  expect(await lastBody()).toBe("***word***");
});

test("a_line_break_is_not_offered_where_markdown_has_none", async () => {
  await edit("## Head");
  cursor("end");
  press("Enter", { shiftKey: true });
  expect(bodyEditor().state.doc.child(0).childCount).toBe(1);
  typeBody("plain");
  press("Enter");
  newTable(2, 3);
  type("a");
  press("Enter", { shiftKey: true });
  type("b");
  await vi.waitFor(() => expect(saved[saved.length - 1]?.body_md).toContain("| ab |  |"), { timeout: 2000 });
});

function newTable(columns: number, rows: number) {
  click("Table");
  click(`${columns} columns, ${rows} ${rows === 1 ? "row" : "rows"}`);
}

test("a_table_is_made_at_the_size_picked_and_filled_with_tab_and_enter", async () => {
  await edit("");
  newTable(3, 2);
  type("Year");
  press("Tab");
  type("Event");
  press("Enter"); // down the column
  type("Flood");
  press("Enter"); // past the last row: a new one
  type("Truce");
  expect(await lastBody()).toBe("| Year | Event |  |\n| --- | --- | --- |\n|  | Flood |  |\n|  | Truce |  |");
});

test("the_size_grid_works_from_the_keyboard", async () => {
  await edit("");
  click("Table");
  const cell = (name: string) => screen.getByRole("button", { name });
  expect(document.activeElement).toBe(cell("2 columns, 3 rows"));
  fireEvent.keyDown(document.activeElement!, { key: "ArrowRight" });
  fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
  expect(document.activeElement).toBe(cell("3 columns, 2 rows"));
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  expect(screen.queryByRole("button", { name: "3 columns, 2 rows" })).toBeNull();
});

test("rows_and_columns_are_added_and_removed_around_the_cursor", async () => {
  await edit("Text\n\n| a | b |\n| :-: | --- |\n| 1 | 2 |");
  expect(screen.queryByRole("group", { name: "Table" })).toBeNull();
  const inCell = (text: string) => {
    let at = 0;
    bodyEditor().state.doc.descendants((n, pos) => void (n.isText && n.text === text && (at = pos)));
    cursor(at);
  };
  const body = async (md: string) => vi.waitFor(() => expect(saved[saved.length - 1]?.body_md).toBe(`Text\n\n${md}`), { timeout: 2000 });
  inCell("1");
  click("Add row below");
  await body("| a | b |\n| :-: | --- |\n| 1 | 2 |\n|  |  |");
  click("Add column to the left");
  await body("|  | a | b |\n| --- | :-: | --- |\n|  | 1 | 2 |\n|  |  |  |");
  click("Remove column");
  await body("|  | b |\n| --- | --- |\n|  | 2 |\n|  |  |");
  // The top row is the header in Markdown, so whichever row is on top becomes it.
  inCell("b");
  click("Remove row");
  await body("|  | 2 |\n| --- | --- |\n|  |  |");
  inCell("2");
  click("Add row above");
  await body("|  |  |\n| --- | --- |\n|  | 2 |\n|  |  |");
  click("Delete table");
  await vi.waitFor(() => expect(saved[saved.length - 1]?.body_md.trim()).toBe("Text"), { timeout: 2000 });
});

const paste = (html: string) => act(() => void bodyEditor().view.pasteHTML(html, new Event("paste") as ClipboardEvent));
const cursorAfter = (text: string) => {
  let at = 0;
  bodyEditor().state.doc.descendants((n, pos) => void (n.isText && n.text!.endsWith(text) && (at = pos + n.nodeSize)));
  cursor(at);
};

test("lines_pasted_into_a_cell_stay_in_that_cell", async () => {
  await edit("| cat | dog |\n| --- | --- |\n| one | two |");
  cursorAfter("cat");
  paste("<p>l1</p><p><b>l2</b><br>l3</p>");
  expect(await lastBody()).toBe("| catl1 **l2** l3 | dog |\n| --- | --- |\n| one | two |");
});

test("a_new_table_goes_after_the_text_and_keeps_the_selection", async () => {
  await edit("keep this\n\n- one\n- two");
  act(() => void bodyEditor().commands.setTextSelection({ from: 1, to: 10 }));
  newTable(2, 1);
  type("a");
  let two = 0;
  bodyEditor().state.doc.descendants((n, pos) => void (n.text === "two" && (two = pos)));
  cursor(two);
  newTable(2, 1);
  type("b");
  await vi.waitFor(() => expect(saved[saved.length - 1]?.body_md).toBe("keep this\n\n| a |  |\n| --- | --- |\n\n- one\n- two\n\n  | b |  |\n  | --- | --- |"), { timeout: 2000 });
});

test("columns_keep_their_alignment_when_the_table_changes", async () => {
  await edit("| a | b |\n| :-- | --: |\n| 1 | 2 |");
  cursorAfter("a");
  click("Add row above");
  await vi.waitFor(() => expect(saved[saved.length - 1]?.body_md).toBe("|  |  |\n| :-- | --: |\n| a | b |\n| 1 | 2 |"), { timeout: 2000 });
});

test("removing_the_last_row_keeps_the_cursor_in_its_column", async () => {
  await edit("");
  newTable(3, 2);
  type("Year");
  press("Tab");
  type("Ruler");
  press("Tab");
  type("Seat");
  press("Tab");
  type("412");
  click("Remove row");
  click("Remove column");
  expect(await lastBody()).toBe("| Ruler | Seat |\n| --- | --- |");
  // The only row or column left: the table goes with it.
  click("Remove column");
  click("Remove column");
  await vi.waitFor(() => expect(saved[saved.length - 1]?.body_md.trim()).toBe(""), { timeout: 2000 });
});

test("a_table_pasted_from_a_spreadsheet_becomes_a_plain_table", async () => {
  await edit("");
  const html = '<table><tr><td colspan="2">Year</td><td>Who</td></tr><tr><td rowspan="2">412</td><td><b>Flood</b></td><td><p>Ilse</p><p>Varn</p></td></tr><tr><td>Truce</td></tr></table>';
  act(() => void bodyEditor().view.pasteHTML(html, new Event("paste") as ClipboardEvent));
  expect(await lastBody()).toBe("| Year |  | Who |\n| --- | --- | --- |\n| 412 | **Flood** | Ilse Varn |\n|  | Truce |  |");
});

test("the_toolbar_formats_the_text", async () => {
  await edit("word");
  act(() => void bodyEditor().commands.setTextSelection({ from: 1, to: 5 }));
  click("Bold");
  expect(screen.getByRole("button", { name: "Bold" }).getAttribute("aria-pressed")).toBe("true");
  click("Quote");
  click("List");
  expect(await lastBody()).toBe("> - **word**");
  typeBody("");
  newTable(2, 3);
  await vi.waitFor(() => expect(saved[saved.length - 1].body_md).toContain("| --- | --- |"), { timeout: 2000 });
});

test("double_brackets_find_an_entry_and_link_it_by_id", async () => {
  await edit("See");
  cursor("end");
  type(" [[the ni");
  expect((await option(/Tide Council/)).textContent).toBe("Tide CouncilThe NineFactions");
  press("Enter");
  expect(screen.queryByRole("listbox")).toBeNull();
  type(" now");
  expect(await lastBody()).toBe("See [Tide Council](swu://entity/tide) now");
  // The new link works before the page is loaded again.
  fireEvent.click(screen.getByText("Tide Council"));
  expect(screen.getByRole("button", { name: "Open" })).toBeTruthy();
});

test("a_nameless_entry_is_found_as_such_but_the_stand_in_is_not_written", async () => {
  await edit("See");
  const plain = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: unknown) => (cmd === "find_entries" ? Promise.resolve([target("who", "")]) : plain(cmd, args)));
  cursor("end");
  type(" [[wh");
  await option(/^\(no name\)/);
  press("Enter");
  type(" now");
  expect(await lastBody()).toBe("See [Untitled entry](swu://entity/who) now");
});

test("an_at_sign_finds_entries_but_not_inside_an_address", async () => {
  await edit("See");
  cursor("end");
  type(" @sal");
  fireEvent.mouseDown(await option(/Saltmarch/));
  type(" or me@sal");
  await new Promise((r) => setTimeout(r, 50));
  expect(screen.queryByRole("listbox")).toBeNull();
  expect(await lastBody()).toBe("See [Saltmarch](swu://entity/salt) or me@sal");
});

test("enter_right_after_typing_still_takes_the_first_match", async () => {
  await edit("See");
  cursor("end");
  type(" [[salt");
  press("Enter");
  expect(await lastBody()).toBe("See [Saltmarch](swu://entity/salt)");
});

test("escape_closes_the_finder_and_leaves_the_typed_text", async () => {
  await edit("See");
  cursor("end");
  type(" [[sal");
  await option(/Saltmarch/);
  press("Escape");
  type("t");
  await new Promise((r) => setTimeout(r, 50));
  expect(screen.queryByRole("listbox")).toBeNull();
  expect(bodyEditor().getText()).toBe("See [[salt");
});

test("selected_words_become_a_link_and_keep_their_wording", async () => {
  await edit("Ruled the coast.", []);
  act(() => void bodyEditor().commands.setTextSelection({ from: 7, to: 16 }));
  press("k", { ctrlKey: true });
  const box = await screen.findByLabelText("Link to");
  expect((box as HTMLInputElement).value).toBe("the coast");
  fireEvent.change(box, { target: { value: "salt" } });
  await option(/Saltmarch/);
  fireEvent.keyDown(box, { key: "Enter" });
  expect(await lastBody()).toBe("Ruled [the coast](swu://entity/salt).");
});

test("a_link_being_edited_offers_open_and_unlink", async () => {
  await edit("Ruled [the coast](swu://entity/salt).");
  fireEvent.click(screen.getByText("the coast"));
  click("Unlink");
  expect(await lastBody()).toBe("Ruled the coast.");
});

test("opening_a_just_added_link_saves_first_so_the_backlink_is_there", async () => {
  await edit("See");
  cursor("end");
  type(" [[salt");
  await option(/Saltmarch/);
  press("Enter");
  fireEvent.click(screen.getByText("Saltmarch"), { ctrlKey: true });
  await vi.waitFor(() => expect(calls).toContain("get salt"));
  expect(calls.indexOf("update_entry")).toBeGreaterThan(-1);
  expect(calls.indexOf("update_entry")).toBeLessThan(calls.indexOf("get salt"));
});

test("markdown_mode_finds_entries_too", async () => {
  await edit("See ");
  click("Markdown");
  const view = EditorView.findFromDOM(await screen.findByLabelText("Body as Markdown"))!;
  act(() => view.dispatch({ changes: { from: 4, insert: "[[nine" }, selection: { anchor: 10 } }));
  act(() => void startCompletion(view));
  await vi.waitFor(() => expect(completionStatus(view.state)).toBe("active"), { timeout: 2000 });
  expect(currentCompletions(view.state).map((c) => c.apply)).toEqual(["[Tide Council](swu://entity/tide)"]);
});

test("hostile_markdown_runs_nothing", async () => {
  const ran = vi.fn();
  (window as unknown as { ran: unknown }).ran = ran;
  await open(
    '<script>ran()</script>\n\n<img src=x onerror="ran()">\n\nx <b onclick="ran()">y</b>\n\n[a](javascript:ran()) [b](swu://entity/"onclick="ran()) [c](data:text/html,x)\n\n![i](javascript:ran())\n\n```\n<script>ran()</script>\n```',
  );
  const doc = document.querySelector(".doc")!;
  expect(doc.querySelector("script, img, iframe, b, [href], [src]")).toBeNull();
  for (const el of doc.querySelectorAll("*")) expect([...el.attributes].filter((a) => a.name.startsWith("on"))).toEqual([]);
  doc.querySelectorAll("*").forEach((el) => fireEvent.click(el));
  expect(ran).not.toHaveBeenCalled();
  expect(doc.textContent).toContain("<script>ran()</script>");
});

test("a_saved_self_rename_updates_the_open_text", async () => {
  await edit("[Ilse Varn](swu://entity/self)", [target("self", "Ilse Varn")]);
  const base = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: { patch?: object }) =>
    cmd === "update_entry" ? { entry: { ...ilse, ...args.patch, body_md: "[Il$$a](swu://entity/self)" }, problems: [] } : base(cmd, args),
  );
  const name = screen.getByLabelText("Name");
  fireEvent.change(name, { target: { value: "Il$$a" } });
  fireEvent.blur(name);
  await vi.waitFor(() => expect(bodyEditor().getText()).toBe("Il$$a"));
});

test("typing_while_a_self_rename_saves_keeps_the_new_name_in_the_text", async () => {
  await edit("[Ilse Varn](swu://entity/me)", [target("me", "Ilse Varn")]);
  ilse = { ...ilse, body_md: ilse.body_md.replace("me", ilse.id) };
  cleanup();
  render(<Workspace universe={vael} onClose={() => {}} />);
  const sidebar = screen.getByRole("navigation", { name: "Encyclopedia" });
  fireEvent.click(await within(sidebar).findByRole("button", { name: /^Characters/ }));
  fireEvent.click(await within(sidebar).findByRole("button", { name: "Ilse Varn" }));
  fireEvent.click(await screen.findByRole("button", { name: "Edit" }));
  const base = invoke.getMockImplementation()!;
  let answer = () => {};
  invoke.mockImplementation((cmd: string, args: { patch?: { name?: string } }) =>
    cmd === "update_entry" && args.patch?.name
      ? new Promise((r) => (answer = () => r({ entry: { ...ilse, name: "Il$$a", body_md: `[Il$$a](swu://entity/${ilse.id})` }, problems: [] })))
      : base(cmd, args),
  );
  const name = screen.getByLabelText("Name");
  fireEvent.change(name, { target: { value: "Il$$a" } });
  fireEvent.blur(name);
  await vi.waitFor(() => expect(screen.getByText("Saving…")).toBeTruthy());
  cursor("end");
  type(" xy");
  await act(async () => answer());
  await vi.waitFor(() => expect(saved[saved.length - 1]?.body_md).toBe(`[Il$$a](swu://entity/${ilse.id}) xy`), { timeout: 2000 });
  expect(bodyEditor().getText()).toBe("Il$$a xy");
});

test("a_blank_name_is_not_saved_and_the_last_one_comes_back", async () => {
  await edit("text");
  const name = screen.getByLabelText("Name") as HTMLInputElement;
  fireEvent.change(name, { target: { value: "  " } });
  fireEvent.blur(name);
  await vi.waitFor(() => expect(name.value).toBe("Ilse Varn"));
  expect(screen.getByText("An entry needs a name, so the last one is kept")).toBeTruthy();
  expect(saved).toEqual([]);
});
