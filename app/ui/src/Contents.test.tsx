import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { type Line, readLines } from "./headings";
import { bodyEditor } from "./testing";
import Workspace from "./Workspace";

// The contents list of a long article. The test browser has no layout: widths and places are stubbed.
const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const at = (html: string) => Object.assign(document.createElement("div"), { innerHTML: html });
const outline = (lines: Line[]) => lines.map((l) => `${"-".repeat(l.depth)}${l.text}`);

test("skipped_levels_stand_under_the_nearest_higher_one_and_empty_headings_are_left_out", () => {
  const { lines } = readLines(at('<div class="doc"><h2>A</h2><h4>A1</h4><h3>A2</h3><h2> </h2><h1>B</h1><h2>B1</h2></div><section data-part aria-label="Files"><h2>Files</h2></section>'));
  expect(outline(lines)).toEqual(["A", "-A1", "-A2", "B", "-B1", "Files"]);
  expect(lines.map((l) => l.part)).toEqual([false, false, false, false, false, true]);
});

test("a_heading_in_a_quotation_is_not_one_of_the_article", () => {
  expect(readLines(at('<div class="doc"><h2>A</h2><blockquote><h2>Quoted</h2></blockquote><h2>B</h2></div>')).lines.map((l) => l.text)).toEqual(["A", "B"]);
});

test("two_headings_of_the_same_name_are_told_apart", () => {
  const { lines } = readLines(at('<div class="doc"><h2>Early years</h2><h2>Exile</h2><h2>Early years</h2></div>'));
  expect(new Set(lines.map((l) => l.key)).size).toBe(3);
});

test("a_list_is_worth_showing_from_three_headings_or_three_parts_where_no_text_is", () => {
  const part = (n: string) => `<section data-part aria-label="${n}"></section>`;
  const worth = (html: string) => readLines(at(html)).worth;
  expect(worth('<div class="doc"><h2>A</h2><h2>B</h2></div>' + part("Pictures") + part("Files") + part("Relationships"))).toBe(false);
  expect(worth('<div class="doc"><h2>A</h2><h3>B</h3><h2>C</h2></div>')).toBe(true);
  expect(worth('<div class="body-source"></div>' + part("Pictures") + part("Files") + part("Relationships"))).toBe(true);
  expect(worth(part("Facts") + part("Relationships"))).toBe(false);
  expect(worth(part("Pictures") + part("Files") + part("Relationships"))).toBe(false);
});

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 9, created_at: "2026-12-21T00:00:00Z", archived: false };
const war = "## Two widows\n\nText.\n\n## Course\n\nText.\n\n### The ford\n\nText.\n\n### The bridge\n\nText.\n\n## Peace\n\nText.";
const chapters = Array.from({ length: 5 }, (_, i) => `## Chapter ${i}\n\nText.\n\n### Part ${i}a\n\nText.\n\n### Part ${i}b\n\nText.`).join("\n\n");
let body: string;
let wide: number;
/** Where each heading is, from the top of the page; the rest is at 0. */
let tops: Record<string, number>;
const scrolled = vi.fn();
beforeEach(() => {
  localStorage.clear();
  [body, wide, tops] = [war, 1000, {}];
  scrolled.mockReset();
  Element.prototype.scrollIntoView = scrolled;
  Object.defineProperty(HTMLElement.prototype, "offsetWidth", { configurable: true, get: () => wide });
  Object.defineProperty(Element.prototype, "clientHeight", { configurable: true, get: () => 800 });
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const top = tops[this.textContent ?? ""] ?? 0;
    return { top, bottom: top, left: 0, right: 0, width: 0, height: 0, x: 0, y: top, toJSON: () => ({}) };
  });
  invoke.mockReset();
  const entry = () => ({
    id: "fords", type_id: "war", type_name: "War", name: "The Two Fords", summary: "", body_md: body, canon_status: "canon", canon_label: "Canon", attributes: "{}", dates_meta: "{}", dates_unread: [], linked_from: [], archived_links: [], box_caption: "", sources: "", author_notes: "", links: [],
    archived: false, own_version: true, aliases: [], tags: [], calculated: [], attachments: [{ sha256: "cc", name: "ledger.pdf", caption: "", picture: false, kind: "PDF", bytes: 3, width: 0, height: 0, in_box: false, framing: {} }],
  });
  invoke.mockImplementation(async (cmd: string) => ({
    list_timelines: [{ id: "canon", name: "Canon", parent_id: null }], list_categories: [{ type_id: "war", key: "war", name: "War", count: 1, parent_type_id: null }],
    list_entries: [{ id: "fords", name: "The Two Fords", summary: "", aliases: [] }], calendar_year_days: 365, list_pictures: {}, relationships: [], relationship_types: [],
    get_entry: entry(), update_entry: { entry: entry(), problems: [] },
  })[cmd]);
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  for (const [on, what] of [[HTMLElement.prototype, "offsetWidth"], [Element.prototype, "clientHeight"], [Element.prototype, "scrollIntoView"], [window, "matchMedia"]] as const) Reflect.deleteProperty(on, what);
});

const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 40))));
const click = async (b: HTMLElement) => (fireEvent.click(b), await settle());
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const list = () => within(screen.getByRole("navigation", { name: "Contents" }));
const isThere = () => !!screen.queryByRole("navigation", { name: "Contents" });
const rows = () => [...screen.getByRole("navigation", { name: "Contents" }).querySelectorAll(".go")].map((b) => b.textContent);
const current = () => screen.getByRole("navigation", { name: "Contents" }).querySelector("[aria-current]")?.textContent;
const page = () => document.querySelector<HTMLElement>(".page")!;
const items = () => screen.getAllByRole("menuitem").map((i) => i.textContent!.trim());
const keys = async (k: string) => (fireEvent.keyDown(window, { key: k, ctrlKey: true, shiftKey: true }), await settle());
const openFords = async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await settle();
  const side = within(screen.getByRole("navigation", { name: "Encyclopedia" }));
  await click(side.getByRole("button", { name: /^War/ }));
  await click(side.getByRole("button", { name: "The Two Fords" }));
};

test("a_wide_page_has_the_list_beside_the_text", async () => {
  await openFords();
  expect(rows()).toEqual(["Top of the page", "Two widows", "Course", "The ford", "The bridge", "Peace", "Files"]);
  expect(screen.queryByRole("button", { name: "Contents" })).toBeNull();
});

test("an_article_with_few_headings_has_none", async () => {
  body = "## One\n\nText.\n\n## Two\n\nText.";
  await openFords();
  expect(isThere()).toBe(false);
  expect(screen.queryByRole("button", { name: "Contents" })).toBeNull();
  await keys("O");
  expect(isThere()).toBe(false);
});

test("a_narrow_page_has_a_button_whose_list_closes_after_a_choice", async () => {
  wide = 700;
  await openFords();
  expect(isThere()).toBe(false);
  await click(button("Contents"));
  expect(button("Contents").getAttribute("aria-expanded")).toBe("true");
  expect(document.activeElement?.getAttribute("aria-current")).toBeTruthy();
  await click(list().getByRole("button", { name: "Peace" }));
  expect(isThere()).toBe(false);
  expect(document.activeElement?.textContent).toBe("Peace");
  await click(button("Contents"));
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  await settle();
  expect(isThere()).toBe(false);
  expect(document.activeElement).toBe(button("Contents"));
  await click(button("Contents"));
  fireEvent.pointerDown(page());
  await settle();
  expect(isThere()).toBe(false);
});

test("a_line_leads_to_its_heading_with_the_focus", async () => {
  await openFords();
  await click(list().getByRole("button", { name: "The bridge" }));
  expect(document.activeElement).toBe(screen.getByRole("heading", { name: "The bridge" }));
  expect(scrolled.mock.contexts.at(-1)).toBe(document.activeElement);
  expect(scrolled.mock.lastCall![0]).toEqual({ block: "start", behavior: "smooth" });
  await click(list().getByRole("button", { name: "Files" }));
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Files" }));
  await click(list().getByRole("button", { name: "Top of the page" }));
  expect(document.activeElement).toBe(screen.getByRole("heading", { level: 1 }));
});

test("less_motion_means_no_scrolling_about", async () => {
  window.matchMedia = ((q: string) => ({ matches: q.includes("reduced-motion"), addEventListener() {}, removeEventListener() {} })) as unknown as typeof window.matchMedia;
  await openFords();
  await click(list().getByRole("button", { name: "Peace" }));
  expect(scrolled.mock.lastCall![0]).toEqual({ block: "start", behavior: "auto" });
});

test("of_two_headings_with_one_name_the_right_one_is_reached", async () => {
  body = "## Early years\n\nA.\n\n## Exile\n\nB.\n\n## Early years\n\nC.";
  await openFords();
  await click(list().getAllByRole("button", { name: "Early years" })[1]);
  expect(document.activeElement).toBe(screen.getAllByRole("heading", { name: "Early years" })[1]);
});

test("the_line_of_what_is_being_read_is_marked", async () => {
  tops = { "Two widows": 300, Course: 600, "The ford": 900, "The bridge": 1200, Peace: 1500 };
  await openFords();
  tops.ledger = 2000;
  const files = screen.getByRole("region", { name: "Files" });
  tops[files.textContent!] = 1800;
  const scroll = async (by: number) => {
    for (const k in tops) tops[k] -= by;
    fireEvent.scroll(page());
    await settle();
  };
  await scroll(0);
  expect(current()).toBe("Top of the page");
  await scroll(150);
  expect(current()).toBe("Two widows");
  await scroll(600);
  expect(current()).toBe("The ford");
  // Folded away, its chapter stands for it.
  await click(list().getByRole("button", { name: "Under Course" }));
  expect(rows()).not.toContain("The ford");
  expect(current()).toBe("Course");
  // A jump marks its own line, even if the page is too short to bring it to the top.
  await click(list().getByRole("button", { name: "Peace" }));
  await scroll(10);
  expect(current()).toBe("Peace");
  fireEvent.wheel(page());
  await scroll(10);
  expect(current()).toBe("Course");
});

test("in_a_long_list_only_the_chapter_being_read_is_open_until_an_arrow_says_otherwise", async () => {
  body = chapters;
  tops = Object.fromEntries(Array.from({ length: 5 }, (_, i) => [[`Chapter ${i}`, 300 * i + 10], [`Part ${i}a`, 300 * i + 510], [`Part ${i}b`, 300 * i + 600]]).flat());
  await openFords();
  tops[screen.getByRole("region", { name: "Files" }).textContent!] = 9000;
  fireEvent.scroll(page());
  await settle();
  expect(rows()).toEqual(["Top of the page", "Chapter 0", "Part 0a", "Part 0b", "Chapter 1", "Chapter 2", "Chapter 3", "Chapter 4", "Files"]);
  await click(list().getByRole("button", { name: "Under Chapter 3" }));
  expect(list().getByRole("button", { name: "Under Chapter 3" }).getAttribute("aria-expanded")).toBe("true");
  expect(rows()).toContain("Part 3a");
  await click(list().getByRole("button", { name: "Under Chapter 0" }));
  expect(rows()).not.toContain("Part 0a");
});

test("hidden_the_list_is_behind_the_button_and_stays_so", async () => {
  await openFords();
  await click(list().getByRole("button", { name: "Hide contents" }));
  expect(isThere()).toBe(false);
  expect(document.activeElement).toBe(button("Contents"));
  cleanup();
  await openFords();
  expect(isThere()).toBe(false);
  await click(button("Contents"));
  await click(list().getByRole("button", { name: "Keep beside the text" }));
  expect(rows()).toContain("Peace");
  expect(screen.queryByRole("button", { name: "Contents" })).toBeNull();
});

test("the_keys_go_to_the_list_from_anywhere_and_escape_returns", async () => {
  await openFords();
  button("Edit").focus();
  await keys("O");
  expect(list().getAllByRole("button")).toContain(document.activeElement);
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  expect(document.activeElement).toBe(button("Edit"));
  await click(list().getByRole("button", { name: "Hide contents" }));
  button("Edit").focus();
  await keys("O");
  expect(isThere()).toBe(true);
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  await settle();
  expect(isThere()).toBe(false);
  expect(document.activeElement).toBe(button("Edit"));
});

test("right_click_on_a_line_lists_all_that_can_be_done_with_it", async () => {
  await openFords();
  fireEvent.contextMenu(list().getByRole("button", { name: "Course" }));
  expect(items().slice(0, 6)).toEqual(["Go there", "Fold", "Fold all", "Unfold all", "Hide contents", "EditCtrl+Shift+E"]);
  await click(screen.getByRole("menuitem", { name: "Fold all" }));
  expect(rows()).toEqual(["Top of the page", "Two widows", "Course", "Peace", "Files"]);
  fireEvent.contextMenu(list().getByRole("button", { name: "Course" }));
  await click(screen.getByRole("menuitem", { name: "Unfold" }));
  expect(rows()).toContain("The ford");
  fireEvent.contextMenu(list().getByRole("button", { name: "Peace" }));
  expect(items()).not.toContain("Fold");
  await click(screen.getByRole("menuitem", { name: "Go there" }));
  expect(document.activeElement?.textContent).toBe("Peace");
});

test("the_menu_of_a_line_in_the_opened_list_leaves_it_open", async () => {
  wide = 700;
  await openFords();
  await click(button("Contents"));
  fireEvent.contextMenu(list().getByRole("button", { name: "Course" }));
  await settle();
  expect(items().slice(0, 4)).toEqual(["Go there", "Fold", "Fold all", "Unfold all"]);
  fireEvent.pointerDown(screen.getByRole("menuitem", { name: "Fold" }));
  await click(screen.getByRole("menuitem", { name: "Fold" }));
  expect(rows()).not.toContain("The ford");
});

test("the_list_follows_the_writing_and_a_line_puts_the_cursor_there", async () => {
  await openFords();
  await click(button("Edit"));
  act(() => void bodyEditor().commands.insertContentAt(0, "<h2>Causes</h2>"));
  await waitFor(() => expect(rows()[1]).toBe("Causes"));
  act(() => bodyEditor().view.focus());
  await settle();
  await click(list().getByRole("button", { name: "Peace" }));
  expect(bodyEditor().state.selection.$from.parent.textContent).toBe("Peace");
  expect(bodyEditor().view.dom.contains(document.activeElement)).toBe(true);
});

test("escape_after_a_jump_stays_at_the_text", async () => {
  await openFords();
  button("Edit").focus();
  await keys("O");
  await click(list().getByRole("button", { name: "Peace" }));
  const row = list().getByRole("button", { name: "Peace" });
  row.focus();
  fireEvent.keyDown(row, { key: "Escape" });
  expect(document.activeElement).toBe(page());
});

test("the_toolbar_has_two_sizes_of_heading", async () => {
  await openFords();
  await click(button("Edit"));
  act(() => bodyEditor().view.focus());
  await settle();
  act(() => void bodyEditor().commands.setTextSelection(3));
  expect(button("Heading").getAttribute("aria-pressed")).toBe("true");
  await click(button("Sub-heading"));
  expect(bodyEditor().state.selection.$from.parent.attrs.level).toBe(3);
  expect(button("Heading").getAttribute("aria-pressed")).toBe("false");
  expect(button("Sub-heading").getAttribute("aria-pressed")).toBe("true");
});
