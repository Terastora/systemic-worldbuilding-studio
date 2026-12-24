import { act, cleanup, createEvent, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { EditorView } from "@codemirror/view";
import type { Attachment, AttachmentEdit } from "./api";
import { bodyEditor, press, type } from "./testing";
import { T } from "./texts";
import Workspace from "./Workspace";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
document.elementFromPoint = () => null;
vi.stubGlobal("createImageBitmap", async () => ({ width: 600, height: 400, close: () => {} }));

const [A, B, NEW, LOST] = ["a", "b", "c", "d"].map((c) => c.repeat(64));
const file = (sha256: string, name: string, more: Partial<Attachment> = {}): Attachment => ({ sha256, name, caption: "", picture: true, kind: "PNG", bytes: 2e6, width: 600, height: 400, in_box: false, framing: {}, ...more });
const pic = (sha: string, title = "right 40%", caption = "") => `![${caption}](swu://asset/${sha} "${title}")`;
let entry: Record<string, unknown> & { body_md: string; attachments: Attachment[] };
let n = 0;
/** Lets a file that is being stored arrive; null: they arrive at once. */
let arrive: (() => void) | null = null;
let stored: Promise<void> | null = null;
const holdFiles = () => void (stored = new Promise((done) => (arrive = done)));

beforeEach(() => {
  stored = null;
  entry = {
    id: "", type_id: "place", type_name: "Places", name: "Carrowmere", summary: "", calculated: [], body_md: "", canon_status: "canon", canon_label: "Canon", attributes: "{}", dates_meta: "{}", dates_unread: [],
    linked_from: [], archived_links: [], box_caption: "", sources: "", author_notes: "", links: [], archived: false, own_version: true, aliases: [], tags: [], attachments: [file(A, "harbour.png", { caption: "The harbour" }), file(B, "arms.png")],
  };
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: Record<string, unknown> | Uint8Array = {}) => {
    if (cmd === "attach") {
      const name = JSON.parse(new TextDecoder().decode(args as Uint8Array).split("\n")[0])[1] as string;
      const sha256 = name === "harbour.png" ? A : name === "arms.png" ? B : NEW;
      await stored;
      if (sha256 === NEW) entry = { ...entry, attachments: [...entry.attachments, file(NEW, name)] };
      return { sha256, list: entry.attachments };
    }
    const a = args as Record<string, unknown>;
    if (cmd === "set_attachments") {
      const known = [...entry.attachments, file(NEW, "from elsewhere.png")];
      entry = { ...entry, attachments: (a.list as AttachmentEdit[]).map((x) => ({ ...known.find((k) => k.sha256 === x.sha256)!, caption: x.caption })) };
      return entry.attachments;
    }
    if (cmd === "update_entry") return { entry: (entry = { ...entry, ...(a.patch as object) }), problems: [] };
    if (cmd === "asset_data") {
      if (a.sha256 === LOST) throw { kind: "Refused", message: "The file is missing" };
      return new ArrayBuffer(4);
    }
    const answers: Record<string, unknown> = {
      list_timelines: [{ id: "canon", name: "Canon", parent_id: null }],
      list_categories: [{ type_id: "place", key: "place", name: "Places", count: 1 }],
      list_entries: [{ id: entry.id, name: entry.name, summary: "", aliases: [] }],
      get_entry: entry,
      list_pictures: {},
      relationships: [],
      list_canon_statuses: [],
      calendar_year_days: 365,
    };
    return answers[cmd];
  });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const settle = (ms = 30) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const start = async (body: string, editing = true) => {
  Object.assign(entry, { id: `carrow${n++}`, body_md: body });
  render(<Workspace universe={{ id: "u1", name: "Vael", path: "F:/W", schema_version: 9, created_at: "", archived: false }} onClose={() => {}} />);
  const side = within(screen.getByRole("navigation", { name: "Encyclopedia" }));
  fireEvent.click(await side.findByRole("button", { name: /^Places/ }));
  fireEvent.click(await side.findByRole("button", { name: "Carrowmere" }));
  await screen.findByRole("heading", { name: "Carrowmere" });
  if (editing) fireEvent.click(button("Edit"));
  await settle();
};
const saved = async () => (await settle(600), entry.body_md);
const placed = () => [...document.querySelectorAll<HTMLElement>(".placed")];
/** Chooses the picture at child `i` of the text. */
const pick = async (i = 0) => {
  act(() => {
    let at = 0;
    bodyEditor().state.doc.forEach((_, pos, k) => k === i && (at = pos));
    bodyEditor().commands.setNodeSelection(at);
  });
  await settle();
};
const gallery = () => within(document.getElementById("kept-pictures")!);
const menu = (on: Element) => {
  fireEvent.contextMenu(on);
  return screen.getAllByRole("menuitem").map((m) => m.textContent!.trim());
};
/** Gives each part of the text its place: a column 600 wide, each part 100 high, pictures right beside the next part. */
const layout = () => {
  const box = (left: number, top: number, width: number, height: number) => ({ left, top, width, height, right: left + width, bottom: top + height, x: left, y: top, toJSON: () => ({}) });
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const doc = document.querySelector(".doc");
    if (this === doc) return box(0, 0, 600, 1000);
    const parts = [...(doc?.children ?? [])];
    const top = (i: number) => parts.slice(0, i).filter((p) => !p.querySelector(".placed")).length * 100;
    const i = parts.findIndex((p) => p === this || (p.contains(this) && this.matches(".placed")));
    if (i < 0) return box(0, 0, 0, 0);
    return this.matches(".placed") ? box(360, top(i), 240, 80) : box(0, top(i), 600, parts[i].querySelector(".placed") ? 0 : 100);
  });
};
const data = (files: File[] = []) => ({ types: files.length ? ["Files"] : ["placed"], files, dropEffect: "", effectAllowed: "", getData: () => "", setData: () => {} });
const png = (name: string) => new File(["x"], name, { type: "image/png" });
const cursor = (at: number) => act(() => void bodyEditor().commands.setTextSelection(at));
const pasteFile = (name: string, dom: Element = bodyEditor().view.dom) =>
  fireEvent(dom, createEvent.paste(dom, { clipboardData: { files: [png(name)], types: [], items: [], getData: () => "" } }));
const source = () => EditorView.findFromDOM(document.querySelector<HTMLElement>(".cm-editor")!)!;
const at = (what: "dragOver" | "drop", on: Element, x: number, y: number, dataTransfer = data()) => {
  const e = createEvent[what](on, { dataTransfer });
  Object.defineProperties(e, { clientX: { value: x }, clientY: { value: y } });
  return fireEvent(on, e);
};

test("in_reading_a_picture_stands_in_the_text_and_opens_large_and_the_section_below_still_has_all", async () => {
  await start(`One\n\n${pic(A)}\n\nTwo\n\n${pic(B, "left 30%", "Arms of the *town*")}`, false);
  expect(placed().map((p) => [p.className, p.style.getPropertyValue("--w"), p.textContent])).toEqual([
    ["placed right", "40%", "The harbour"],
    ["placed left", "30%", "Arms of the town"],
  ]);
  expect(gallery().getAllByRole("button").length).toBe(2);
  expect(document.querySelector(".in-text")).toBeNull();
  fireEvent.click(within(placed()[1]).getByRole("button", { name: "View large: Arms of the town" }));
  expect(screen.getByRole("dialog").textContent).toContain("2 of 2");
});

test("a_file_dropped_into_the_text_is_attached_and_stands_where_it_was_dropped", async () => {
  await start("One\n\nTwo\n\nThree");
  layout();
  const text = document.querySelector(".doc")!;
  at("dragOver", text, 50, 120, data([png("ferry.png")]));
  expect(document.querySelector(".placed-spot")!.textContent).toBe("Left, 40%");
  at("drop", text, 50, 120, data([png("ferry.png")]));
  expect(document.querySelector(".placed-spot")).toBeNull();
  expect(document.querySelector(".placed-coming")!.textContent).toBe("ferry.png is being stored…");
  expect(await saved()).toBe(`One\n\n${pic(NEW, "left 40%")}\n\nTwo\n\nThree`);
  expect(entry.attachments.length).toBe(3);
  expect(document.querySelector(".placed-coming")).toBeNull();
  // One the entry has already is placed again, without a word that it was there.
  at("drop", text, 300, 390, data([png("harbour.png")]));
  expect(await saved()).toBe(`One\n\n${pic(NEW, "left 40%")}\n\nTwo\n\nThree\n\n${pic(A, "middle 60%")}`);
  expect(screen.queryByRole("alert")).toBeNull();
  // Anywhere else on the page it is only attached.
  entry.attachments = entry.attachments.slice(0, 2);
  at("drop", document.querySelector(".landing")!, 50, 120, data([png("ferry.png")]));
  await settle();
  expect(placed().length).toBe(2);
});

test("a_picture_pasted_into_the_text_goes_before_the_paragraph_being_written", async () => {
  await start("One\n\nTwo");
  cursor(7);
  pasteFile("shot.png");
  await settle();
  type("!");
  expect(await saved()).toBe(`One\n\n${pic(NEW)}\n\nT!wo`);
});

test("a_picture_is_placed_from_the_section_below_also_twice_and_marked_there", async () => {
  await start("One", false);
  menu(gallery().getByRole("button", { name: "View large: The harbour" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Place in the text" }));
  await settle();
  expect(await saved()).toBe(`${pic(A)}\n\nOne`);
  expect(document.querySelectorAll(".in-text").length).toBe(1);
  layout();
  fireEvent.dragStart(gallery().getByRole("button", { name: "View large: The harbour" }).parentElement!, { dataTransfer: data() });
  at("dragOver", document.querySelector(".doc")!, 500, 90);
  at("drop", document.querySelector(".doc")!, 300, 90);
  expect(await saved()).toBe(`${pic(A)}\n\nOne\n\n${pic(A, "middle 60%")}`);
});

test("dragging_moves_a_picture_and_its_side_follows_the_pointer", async () => {
  await start(`${pic(A, "a map, right 35%", "The *quay*")}\n\nOne\n\n*  Two*\n\nThree`);
  layout();
  const text = document.querySelector(".doc")!;
  fireEvent.dragStart(placed()[0].querySelector(".hold")!, { dataTransfer: data() });
  at("dragOver", text, 100, 210);
  expect(document.querySelector(".placed-spot")!.textContent).toBe("Left, 35%");
  at("drop", text, 100, 210);
  expect(await saved()).toBe(`One\n\n*  Two*\n\n${pic(A, "a map, left 35%", "The *quay*")}\n\nThree`);
  act(() => void bodyEditor().commands.undo());
  expect(await saved()).toBe(`${pic(A, "a map, right 35%", "The *quay*")}\n\nOne\n\n*  Two*\n\nThree`);
});

test("the_keys_move_resize_and_take_out_and_typing_goes_on_below", async () => {
  await start(`One\n\n${pic(A)}\n\nTwo`);
  await pick(1);
  press("ArrowDown", { altKey: true });
  press("ArrowDown", { altKey: true }); // already last
  press("ArrowLeft", { altKey: true });
  press("+");
  expect(await saved()).toBe(`One\n\nTwo\n\n${pic(A, "middle 45%")}`);
  expect(document.querySelector(".picture-area [aria-live]")!.textContent).toBe("Middle, 45%");
  press("ArrowUp", { altKey: true });
  press("ArrowUp", { altKey: true });
  press("ArrowUp", { altKey: true });
  press("-");
  type("New");
  expect(await saved()).toBe(`${pic(A, "middle 40%")}\n\nNew\n\nOne\n\nTwo`);
  await pick(0);
  press("Backspace");
  expect(await saved()).toBe("New\n\nOne\n\nTwo");
  expect(gallery().getAllByRole("button", { name: /View large/ }).length).toBe(2);
});

test("the_bar_stands_over_the_picture_and_under_it_where_there_is_no_room", async () => {
  await start(`${pic(A)}\n\nOne`);
  let top = 500;
  const rect = Element.prototype.getBoundingClientRect;
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    if (this.matches(".placed")) return { top } as DOMRect;
    return this.matches(".editor-bar") ? ({ bottom: 120 } as DOMRect) : rect.call(this);
  });
  await pick();
  const under = () => screen.getByRole("toolbar", { name: "This picture" }).classList.contains("under");
  expect(under()).toBe(false);
  top = 121;
  fireEvent.scroll(document.querySelector(".page")!);
  expect(under()).toBe(true);
});

test("the_bar_changes_side_and_caption_each_a_step_of_undo", async () => {
  await start(`${pic(A)}\n\nOne`);
  expect(screen.queryByRole("toolbar")).toBeNull();
  await pick();
  const bar = within(screen.getByRole("toolbar", { name: "This picture" }));
  expect(bar.getByRole("button", { name: "Right" }).getAttribute("aria-pressed")).toBe("true");
  fireEvent.click(bar.getByRole("button", { name: "Full width" }));
  fireEvent.click(bar.getByRole("button", { name: "Left" }));
  const box = screen.getByLabelText<HTMLTextAreaElement>("Caption in the text: The harbour");
  expect([box.value, box.placeholder]).toEqual(["", "The harbour"]);
  fireEvent.focus(box);
  fireEvent.change(box, { target: { value: "Low [tide] " } });
  expect(screen.getByLabelText<HTMLTextAreaElement>(/^Caption in the text/).value).toBe("Low [tide] ");
  expect(await saved()).toBe(`${pic(A, "left 40%", "Low \\[tide\\] ")}\n\nOne`);
  for (const body of [pic(A, "left 40%"), pic(A, "full 40%"), pic(A)]) {
    act(() => void bodyEditor().commands.undo());
    expect(await saved()).toBe(`${body}\n\nOne`);
  }
  fireEvent.click(within(screen.getByRole("toolbar")).getByRole("button", { name: "Take out of the text" }));
  expect(await saved()).toBe("One");
}, 10000);

test("dragging_an_edge_shows_the_width_and_is_one_change", async () => {
  await start(`${pic(A)}\n\nOne`);
  Object.defineProperty(document.querySelector(".doc")!, "clientWidth", { value: 600 });
  const edge = placed()[0].querySelector(".grip.before")!;
  expect(placed()[0].querySelector(".grip.after")).toBeNull();
  const pull = (what: string, x: number) => act(() => void edge.dispatchEvent(Object.assign(new MouseEvent(what, { bubbles: true, clientX: x }), { pointerId: 1 })));
  pull("pointerdown", 360);
  pull("pointermove", 300);
  expect(document.querySelector(".percent")!.textContent).toBe("50%");
  pull("pointermove", 270);
  pull("pointerup", 270);
  expect(await saved()).toBe(`${pic(A, "right 55%")}\n\nOne`);
  pull("pointerdown", 300);
  pull("pointermove", 100);
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(placed()[0].style.getPropertyValue("--w")).toBe("55%");
  act(() => void bodyEditor().commands.undo());
  expect(await saved()).toBe(`${pic(A)}\n\nOne`);
});

test("the_right_click_menu_has_everything_also_in_reading", async () => {
  await start(`One\n\n${pic(A)}\n\nTwo`, false);
  expect(menu(placed()[0])).toEqual([
    "View large", "Save a copy", "Use as the entry's picture", "Use as background", "LeftAlt+←", "Middle", "RightAlt+→", "Full width", "Larger+", "Smaller−", "Move upAlt+↑", "Move downAlt+↓", "Edit the caption here", "Take out of the textDelete",
  ]);
  fireEvent.click(screen.getByRole("menuitem", { name: /^Move up/ }));
  await settle();
  expect(button("Done")).toBeTruthy();
  expect(await saved()).toBe(`${pic(A)}\n\nOne\n\nTwo`);
  menu(placed()[0]);
  fireEvent.click(screen.getByRole("menuitem", { name: "Edit the caption here" }));
  await settle();
  expect(document.activeElement).toBe(screen.getByLabelText(/^Caption in the text/));
});

test("a_picture_removed_from_the_entry_stays_in_the_text_and_says_so", async () => {
  await start(`${pic(A)}\n\nOne`);
  fireEvent.click(button("Remove harbour.png"));
  await settle(1300);
  expect(screen.getByText("Removed: The harbour. It is still in the text.")).toBeTruthy();
  expect(entry.attachments.map((a) => a.name)).toEqual(["arms.png"]);
  expect(entry.body_md).toBe(`${pic(A)}\n\nOne`);
  expect(document.querySelector(".placed-note")!.textContent).toContain("This picture was removed from the entry.");
  fireEvent.click(within(placed()[0]).getByRole("button", { name: "Take out of the text" }));
  expect(await saved()).toBe("One");
});

test("a_picture_that_is_not_stored_says_so_in_its_place", async () => {
  await start(`${pic(LOST)}\n\nOne`, false);
  expect(placed()[0].textContent).toBe("This picture was removed");
  fireEvent.click(button("Edit"));
  await settle();
  expect(within(placed()[0]).queryByRole("button", { name: "Add it again" })).toBeNull();
  expect(within(placed()[0]).getByRole("button", { name: "Take out of the text" })).toBeTruthy();
});

test("a_picture_pasted_with_text_from_another_entry_is_added_here_too", async () => {
  await start("One");
  const html = (sha: string) => `<p>Two</p><figure data-asset="${sha}" data-alt="Seal" data-look="left 30%"><figcaption>Seal</figcaption></figure><p>Three</p>`;
  const paste = (sha: string) => act(() => void bodyEditor().view.pasteHTML(html(sha), new Event("paste") as ClipboardEvent));
  paste(NEW);
  expect(await saved()).toContain(pic(NEW, "left 30%", "Seal"));
  expect(entry.attachments.map((a) => a.sha256)).toEqual([A, B, NEW]);
  paste(LOST);
  await settle();
  expect(entry.attachments.length).toBe(3);
  expect(screen.getByText(/isn't stored in this universe/)).toBeTruthy();
});

test("in_markdown_a_picture_becomes_a_line_before_the_paragraph", async () => {
  await start("One\nmore");
  fireEvent.click(button("Markdown"));
  menu(gallery().getByRole("button", { name: "View large: arms.png" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Place in the text" }));
  expect(await saved()).toBe(`${pic(B)}\n\nOne\nmore`);
});

test("a_file_that_arrives_leaves_the_author_writing", async () => {
  holdFiles();
  await start("One\n\nTwo");
  cursor(9);
  pasteFile("shot.png");
  await settle();
  type(" sh");
  arrive!();
  await settle();
  expect(placed().length).toBe(1);
  type("ips");
  expect(bodyEditor().state.selection.empty).toBe(true);
  expect(await saved()).toBe(`One\n\n${pic(NEW)}\n\nTwo ships`);
});

test.each([
  ["heading", () => bodyEditor().commands.setHeading({ level: 2 }), "## Two"],
  ["list", () => bodyEditor().commands.toggleBulletList(), "- Two"],
  ["quote", () => bodyEditor().commands.toggleBlockquote(), "> Two"],
])("a_file_keeps_its_place_when_the_paragraph_becomes_a_%s_meanwhile", async (_, make, after) => {
  holdFiles();
  await start("One\n\nTwo\n\nThree");
  cursor(7);
  pasteFile("shot.png");
  await settle();
  act(() => void make());
  expect(document.querySelectorAll(".doc > .placed-coming").length).toBe(1);
  arrive!();
  expect(await saved()).toBe(`One\n\n${pic(NEW)}\n\n${after}\n\nThree`);
  expect(document.querySelector(".placed-coming")).toBeNull();
});

test("a_file_whose_paragraph_was_joined_or_deleted_meanwhile_still_gets_a_place", async () => {
  holdFiles();
  await start("One\n\nTwo\n\nThree");
  cursor(7);
  pasteFile("shot.png");
  await settle();
  act(() => void bodyEditor().commands.deleteRange({ from: 2, to: 8 }));
  arrive!();
  expect(await saved()).toBe(`${pic(NEW)}\n\nOo\n\nThree`);
});

test("a_file_that_arrives_after_done_is_still_placed", async () => {
  holdFiles();
  await start("One\n\nTwo");
  cursor(7);
  pasteFile("shot.png");
  await settle();
  fireEvent.click(button("Done"));
  await settle();
  arrive!();
  expect(await saved()).toBe(`One\n\n${pic(NEW)}\n\nTwo`);
  expect(placed().length).toBe(1);
});

test("a_file_that_finds_the_text_closed_says_so", async () => {
  holdFiles();
  await start("One");
  pasteFile("shot.png");
  await settle();
  fireEvent.click(button("Markdown"));
  arrive!();
  expect(await saved()).toBe("One");
  expect(screen.getByText(T.placed.notPlaced("shot.png"))).toBeTruthy();
});

test("several_pictures_stay_in_the_order_they_were_given", async () => {
  holdFiles();
  await start("One\n\nTwo");
  cursor(7);
  for (const name of ["harbour.png", "arms.png", "shot.png"]) pasteFile(name);
  await settle();
  arrive!();
  stored = null;
  await settle(60);
  expect(await saved()).toBe(`One\n\n${pic(A)}\n\n${pic(B)}\n\n${pic(NEW)}\n\nTwo`);
  // Also below one that is chosen.
  await pick(1);
  pasteFile("arms.png");
  await settle();
  expect(await saved()).toBe(`One\n\n${pic(A)}\n\n${pic(B)}\n\n${pic(B)}\n\n${pic(NEW)}\n\nTwo`);
});

test.each([0, 1])("enter_on_a_chosen_picture_goes_on_below_it_%i", async (i) => {
  const body = i ? `One\n\n${pic(A)}\n\nTwo` : `${pic(A)}\n\nTwo`;
  await start(body);
  await pick(i);
  press("Enter");
  type("New");
  expect(await saved()).toBe(body.replace("Two", "New\n\nTwo"));
});

test("a_picture_pasted_with_text_into_a_table_goes_after_the_table", async () => {
  await start("| a | b |\n| --- | --- |\n| c | d |\n\nEnd");
  let cell = 0;
  bodyEditor().state.doc.descendants((n, pos) => void (n.text === "c" && (cell = pos + 1)));
  cursor(cell);
  const figure = (sha: string) => `<figure data-asset="${sha}" data-alt="" data-look="left 30%"></figure>`;
  act(() => void bodyEditor().view.pasteHTML(`<p>x</p>${figure(A)}<p>y</p>${figure(B)}`, new Event("paste") as ClipboardEvent));
  const body = await saved();
  expect(body).toMatch(/\| c ?x y \| d \|/);
  expect(body.endsWith(`|\n\n${pic(A, "left 30%")}\n\n${pic(B, "left 30%")}\n\nEnd`)).toBe(true);
  for (let i = 0; i < 2; i++) act(() => void bodyEditor().commands.undo());
  expect(await saved()).toBe("| a | b |\n| --- | --- |\n| c | d |\n\nEnd");
});

test("in_markdown_files_stay_where_they_were_dropped_in_their_order_and_leave_the_cursor", async () => {
  holdFiles();
  await start("One\n\nTwo\n\nThree");
  fireEvent.click(button("Markdown"));
  const view = source();
  vi.spyOn(view, "posAtCoords").mockReturnValue(5 as never);
  act(() => view.dispatch({ selection: { anchor: 10 } }));
  at("drop", view.contentDOM, 1, 1, data([png("harbour.png"), png("arms.png")]));
  await settle();
  act(() => view.dispatch({ changes: { from: 0, insert: "Zero\n\n" } }));
  arrive!();
  await settle(60);
  expect(await saved()).toBe(`Zero\n\nOne\n\n${pic(A)}\n\n${pic(B)}\n\nTwo\n\nThree`);
  const { head } = view.state.selection.main;
  expect(view.state.doc.sliceString(head)).toBe("Three");
});

test("typing_does_not_draw_the_pictures_again", async () => {
  await start(`One\n\n${pic(A)}\n\n${pic(B)}`);
  cursor(4);
  const drawn = vi.spyOn(T.placed, "captionOf");
  type("abc");
  await settle();
  expect(drawn).not.toHaveBeenCalled();
});

test("while_the_facts_are_shown_files_go_under_the_article_and_one_on_its_way_says_so", async () => {
  holdFiles();
  await start("One");
  pasteFile("shot.png");
  await settle();
  fireEvent.click(button("Facts"));
  await settle();
  expect(document.querySelector(".doc")).toBeNull();
  arrive!();
  await settle();
  expect(screen.getByText(T.placed.notPlaced("shot.png"))).toBeTruthy();
  stored = null;
  at("dragOver", document.querySelector(".facts-sheet")!, 5, 5, data([png("harbour.png")]));
  at("drop", document.querySelector(".facts-sheet")!, 5, 5, data([png("harbour.png")]));
  expect(await saved()).toBe("One");
  // The page turns to where they are.
  expect(document.querySelector(".doc")).toBeTruthy();
  expect(gallery().getAllByRole("button", { name: /View large/ }).length).toBe(3);
  fireEvent.click(button("Facts"));
  await settle();
  pasteFile("arms.png", document.body);
  expect(await saved()).toBe("One");
  expect(document.querySelector(".doc")).toBeTruthy();
});
