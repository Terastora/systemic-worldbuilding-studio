import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { MarkdownSerializer } from "prosemirror-markdown";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { openPages } from "./testing";
import Workspace from "./Workspace";

// The two views of an entry's page, and the way up from it (#19).
const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 9, created_at: "2026-12-21T00:00:00Z", archived: false };
const field = (key: string, label: string) => ({ id: key, key, label, kind: "text", required: false, indexed: false, min: null, max: null, pattern: null, options: [], target_type: null });
const category = (type_id: string, name: string, parent_type_id: string | null) => ({ type_id, key: type_id, name, count: 1, parent_type_id });
let maud: Record<string, unknown>;
let saved: Record<string, string>[];
beforeEach(() => {
  localStorage.clear();
  saved = [];
  maud = {
    id: "maud", type_id: "noble", type_name: "Noble", name: "Maud", summary: "Queen for twenty years", body_md: "She rode north.", canon_status: "canon", canon_label: "Canon",
    attributes: '{"epithet":"the Owl","old":"kept"}', dates_meta: '{"from":{"entered":"year 968"}}', dates_unread: [], linked_from: [{ id: "x", name: "Osric", summary: "", aliases: [] }], archived_links: [], box_caption: "", sources: "", author_notes: "", links: [], archived: false, own_version: true,
    aliases: ["Owl"], tags: ["coast"], calculated: [], attachments: [{ sha256: "aa", name: "maud.png", caption: "", picture: true, kind: "PNG", bytes: 9, width: 10, height: 10, in_box: false, framing: {} }],
  };
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: { id?: string; patch?: Record<string, string> } = {}) => {
    if (cmd === "update_entry") {
      saved.push(args.patch!);
      maud = { ...maud, ...Object.fromEntries(Object.entries(args.patch!).filter(([, v]) => v != null)) };
      return { entry: maud, problems: [] };
    }
    return {
      list_timelines: [{ id: "canon", name: "Canon", parent_id: null }],
      list_categories: [category("being", "Being", null), category("noble", "Noble", "person"), category("person", "Person", "being")],
      list_entries: [{ id: "maud", name: "Maud", summary: "", aliases: [] }], get_entry: maud, get_type: { id: "noble", key: "noble", name: "Noble", parent_type_id: "person", schema_version: 1, fields: [field("epithet", "Epithet")], inherited: [], entry_count: 1, child_count: 0 },
      list_canon_statuses: [{ key: "canon", label: "Canon" }, { key: "draft", label: "Draft" }], calendar_year_days: 365, list_pictures: {}, relationships: [], relationship_types: [],
    }[cmd];
  });
});
afterEach(cleanup);

const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 20))));
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const click = async (b: HTMLElement) => (fireEvent.click(b), await settle());
const sidebar = () => within(screen.getByRole("navigation", { name: "Encyclopedia" }));
const details = () => within(screen.getByRole("complementary", { name: "Details" }));
const facts = () => within(screen.getByRole("region", { name: "Facts" }));
const crumbs = () => within(screen.getByRole("navigation", { name: "Where this page is" }));
const openMaud = async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await settle();
  await click(sidebar().getByRole("button", { name: /^Noble/ }));
  await click(sidebar().getByRole("button", { name: "Maud" }));
};
const items = () => screen.getAllByRole("menuitem").map((i) => i.textContent!.trim());

test("the_fields_stand_in_the_panel_or_in_the_middle_never_in_both", async () => {
  await openMaud();
  expect(button("Article").getAttribute("aria-pressed")).toBe("true");
  expect(details().getByText("the Owl")).toBeTruthy();
  expect(screen.getByLabelText("Body")).toBeTruthy();
  await click(button("Facts"));
  expect(facts().getByText("the Owl")).toBeTruthy();
  expect(facts().getByText("year 968")).toBeTruthy();
  expect(facts().getByText("kept")).toBeTruthy();
  expect(details().queryByText("the Owl")).toBeNull();
  // What isn't a field stays beside it, and the status is said there now.
  for (const text of ["Canon", "Owl", "coast", "Osric"]) expect(details().getByText(text)).toBeTruthy();
  expect(screen.queryByLabelText("Body")).toBeNull();
  expect(screen.getByText("Queen for twenty years")).toBeTruthy();
});

test("text_that_cannot_be_written_is_not_left_until_it_is_undone", async () => {
  await openMaud();
  await click(button("Edit"));
  const { editor } = document.querySelector<HTMLElement & { editor: import("@tiptap/core").Editor }>(".doc[contenteditable=true]")!;
const refuses = vi.spyOn(MarkdownSerializer.prototype, "serialize").mockImplementation(() => {
    throw new Error("no such text");
  });
  act(() => void editor.commands.insertContentAt(0, "<p>Lost?</p>"));
  refuses.mockRestore();
  // A save of something else doesn't have it either.
  fireEvent.change(screen.getByRole("textbox", { name: "Summary" }), { target: { value: "Regent" } });
  fireEvent.blur(screen.getByRole("textbox", { name: "Summary" }));
  await act(async () => void (await new Promise((r) => setTimeout(r, 50))));
  expect(maud.summary).toBe("Regent");
  await click(button("Facts"));
  expect(button("Article").getAttribute("aria-pressed")).toBe("true");
  expect(screen.getAllByText(/can't be written/).length).toBeGreaterThan(0);
  act(() => void editor.commands.undo());
  await click(button("Facts"));
  expect(button("Facts").getAttribute("aria-pressed")).toBe("true");
});

test("a_result_stands_with_the_fields_in_both_views", async () => {
  maud.calculated = [{ key: "epithet", shown: "about 46", needs: [], how: "" }];
  const plain = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: object) => {
    const answer = await plain(cmd, args);
    return cmd === "get_type" ? { ...answer, fields: [{ ...field("epithet", "Age"), kind: "calculated" }] } : answer;
  });
  await openMaud();
  expect(details().getByText("about 46")).toBeTruthy();
  await click(button("Facts"));
  expect(facts().getByText("about 46")).toBeTruthy();
  expect(details().queryByText("about 46")).toBeNull();
});

test("a_field_changed_in_the_facts_is_saved_once_and_shows_in_the_article", async () => {
  await openMaud();
  await click(button("Facts"));
  await click(button("Edit"));
  expect(details().getByLabelText("Canon status")).toBeTruthy();
  expect(details().queryByLabelText("Epithet")).toBeNull();
  fireEvent.change(facts().getByLabelText("Epithet"), { target: { value: "the Bold" } });
  await click(button("Article"));
  expect(details().getByLabelText<HTMLInputElement>("Epithet").value).toBe("the Bold");
  await click(button("Done"));
  expect(saved.map((s) => s.attributes && JSON.parse(s.attributes).epithet)).toEqual(["the Bold"]);
});

test("the_view_is_remembered_and_changed_by_keys_and_from_the_menu", async () => {
  await openMaud();
  fireEvent.keyDown(window, { key: "L", ctrlKey: true, shiftKey: true });
  await settle();
  expect(button("Facts").getAttribute("aria-pressed")).toBe("true");
  expect(document.activeElement?.className).toContain("page");
  cleanup();
  await openMaud();
  expect(facts().getByText("the Owl")).toBeTruthy();
  fireEvent.contextMenu(document.querySelector(".page")!);
  expect(items().some((i) => i.startsWith("Show article") && i.includes("Ctrl+Shift+L"))).toBe(true);
  await click(screen.getByRole("menuitem", { name: /^Show article/ }));
  expect(screen.getByLabelText("Body")).toBeTruthy();
});

test("without_any_facts_the_view_says_so", async () => {
  Object.assign(maud, { attributes: "{}", dates_meta: "{}" });
  await openMaud();
  await click(button("Facts"));
  expect(facts().getByText(/^No facts yet/)).toBeTruthy();
});

test("pictures_are_reached_from_the_facts_too", async () => {
  await openMaud();
  await click(button("Facts"));
  expect(screen.queryByRole("region", { name: "Pictures" })).toBeNull();
  await click(details().getByRole("button", { name: "1 picture" }));
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Pictures" }));
  await click(button("Facts"));
  const chosen = vi.spyOn(HTMLInputElement.prototype, "click").mockImplementation(() => {});
  fireEvent.contextMenu(document.querySelector(".page")!);
  await click(screen.getByRole("menuitem", { name: /^Add pictures or files/ }));
  expect(chosen).toHaveBeenCalled();
  chosen.mockRestore();
  expect(button("Article").getAttribute("aria-pressed")).toBe("true");
});

test("the_way_up_names_every_parent_type_and_each_step_opens", async () => {
  await openMaud();
  expect(crumbs().getAllByRole("listitem").map((c) => c.textContent)).toEqual(["Vael", "Being", "Person", "Noble", "Maud"]);
  expect(crumbs().getByText("Maud").getAttribute("aria-current")).toBe("page");
  await click(crumbs().getByRole("button", { name: "Person" }));
  expect(screen.getByRole("heading", { level: 1, name: "Person" })).toBeTruthy();
  await click(button("Back"));
  await click(crumbs().getByRole("button", { name: "Vael" }));
  expect(within(openPages()).getByRole("button", { name: "Overview" }).getAttribute("aria-current")).toBeTruthy();
});

test("each_step_of_the_way_up_has_its_own_menu", async () => {
  await openMaud();
  fireEvent.contextMenu(crumbs().getByRole("button", { name: "Being" }));
  expect(items()).toEqual(["Open", "New entry", "Edit type", "Choose a picture…", "Choose a background for all entries of Being…", "Show the drawn map instead for all entries of Being"]);
  fireEvent.contextMenu(crumbs().getByRole("button", { name: "Vael" }));
  expect(items().slice(0, 3)).toEqual(["Open", "Rename…", "Choose a picture…"]);
  await click(screen.getByRole("menuitem", { name: "Rename…" }));
  expect(screen.getByRole<HTMLInputElement>("textbox", { name: "Universe name" }).value).toBe("Vael");
});

test("a_type_that_is_its_own_ancestor_does_not_hang_the_page", async () => {
  const { categoryPath } = await import("./Crumbs");
  const loop = [category("a", "A", "b"), category("b", "B", "a")];
  expect(categoryPath(loop, "a").map((c) => c.name)).toEqual(["B", "A"]);
  expect(categoryPath(loop, "gone")).toEqual([]);
});
