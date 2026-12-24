import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Category } from "./bindings/Category";
import type { Entry } from "./bindings/Entry";
import type { EntrySummary } from "./bindings/EntrySummary";
import type { TimelineInfo } from "./bindings/TimelineInfo";
import type { UniverseInfo } from "./bindings/UniverseInfo";
import { openPages } from "./testing";
import Workspace from "./Workspace";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael: UniverseInfo = {
  id: "u1",
  name: "Vael",
  path: "F:/Worlds/Vael",
  schema_version: 2,
  created_at: "2026-12-21T00:00:00Z",
  archived: false,
};
const timelines: TimelineInfo[] = [
  { id: "canon", name: "Canon", parent_id: null },
  { id: "alt", name: "Ilse never rules", parent_id: "canon" },
];
const ilse: Entry = {
  id: "ilse",
  type_id: "person",
  type_name: "Characters",
  name: "Ilse Varn",
  summary: "Queen of Saltmarch",
  body_md: "Rose to power after the Drowned Year.",
  canon_status: "canon",
  canon_label: "Canon",
  attributes: '{"title": "Queen"}',
  dates_meta: '{"from": {"entered": "389 AF"}, "to": {"entered": "438 AF"}}', dates_unread: [],
  linked_from: [{ id: "salt", name: "Saltmarch", summary: "", aliases: [] }],
  archived_links: [], box_caption: "", sources: "", author_notes: "", links: [],
  archived: false,
  own_version: true,
  aliases: [],
  tags: [],
  attachments: [],
  calculated: [],
};
const salt: Entry = { ...ilse, id: "salt", type_id: "place", type_name: "Places", name: "Saltmarch", summary: "A drowned kingdom", body_md: "", attributes: "{}", dates_meta: "{}", dates_unread: [], linked_from: [] };

let categories: Category[] = [];
let entries: Record<string, EntrySummary[]> = {};
beforeEach(() => {
  categories = [
    { type_id: "person", key: "person", name: "Characters", count: 2, parent_type_id: null },
    { type_id: "place", key: "place", name: "Places", count: 1, parent_type_id: null },
  ];
  entries = {
    person: [
      { id: "ilse", name: "Ilse Varn", summary: "Queen of Saltmarch", aliases: [] },
      { id: "oren", name: "Oren the Elder", summary: "", aliases: [] },
    ],
    place: [{ id: "salt", name: "Saltmarch", summary: "A drowned kingdom", aliases: [] }],
  };
  localStorage.clear();
  invoke.mockReset();
  invoke.mockImplementation((cmd: string, args: Record<string, string>) => {
    const answers: Record<string, unknown> = {
      list_timelines: timelines,
      list_categories: args?.timeline === "alt" ? [{ ...categories[0], count: 1 }, categories[1]] : categories,
      list_entries: entries[args?.typeId] ?? [],
      get_entry: { ilse, salt }[args?.id as "ilse" | "salt"] ?? null,
    };
    return Promise.resolve(answers[cmd]);
  });
});
afterEach(cleanup);

const sidebar = () => screen.getByRole("navigation", { name: "Encyclopedia" });
const openEntry = async (category: string, entry: string) => {
  fireEvent.click(await within(sidebar()).findByRole("button", { name: new RegExp(`^${category}`) }));
  fireEvent.click(await within(sidebar()).findByRole("button", { name: entry }));
};

test("sidebar_lists_categories_with_counts_in_canon", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  expect(await within(sidebar()).findByRole("button", { name: "Characters 2" })).toBeTruthy();
  expect(within(sidebar()).getByRole("button", { name: "Places 1" })).toBeTruthy();
  expect(invoke).toHaveBeenCalledWith("list_categories", { timeline: "canon" });
});

test("expanding_a_category_lists_its_entries", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.click(await within(sidebar()).findByRole("button", { name: "Characters 2" }));
  expect(await within(sidebar()).findByRole("button", { name: "Oren the Elder" })).toBeTruthy();
  expect(invoke).toHaveBeenCalledWith("list_entries", { timeline: "canon", typeId: "person" });
});

test("opening_an_entry_shows_its_article_and_infobox", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  const article = await screen.findByRole("article");
  expect(within(article).getByRole("heading", { level: 1 }).textContent).toBe("Ilse Varn");
  expect(within(article).getByText(/^Characters ·/)).toBeTruthy();
  expect(within(article).getByText("Canon")).toBeTruthy();
  expect(within(article).getByText("Rose to power after the Drowned Year.")).toBeTruthy();
  const details = screen.getByRole("complementary", { name: "Details" });
  expect(within(details).getByText("389 AF")).toBeTruthy();
  expect(within(details).getByText("438 AF")).toBeTruthy();
  expect(within(details).getByText("Queen")).toBeTruthy();
  expect(invoke).toHaveBeenCalledWith("get_entry", { timeline: "canon", id: "ilse" });
});

test("linked_from_opens_the_linking_entry_in_a_new_tab", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  const details = await screen.findByRole("complementary", { name: "Details" });
  fireEvent.click(await within(details).findByRole("button", { name: "Saltmarch" }));
  expect((await screen.findByRole("heading", { level: 1, name: "Saltmarch" })).textContent).toBe("Saltmarch");
  const tabs = openPages();
  expect(within(tabs).getAllByRole("button", { name: /^(?!Close)/ }).map((t) => t.textContent)).toEqual(["Overview", "Ilse Varn", "Saltmarch"]);
});

test("tabs_switch_and_close", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  await screen.findByRole("article");
  fireEvent.click(within(openPages()).getByRole("button", { name: "Overview" }));
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Vael");
  fireEvent.click(screen.getByRole("button", { name: "Close Ilse Varn" }));
  expect(within(openPages()).queryByRole("button", { name: "Ilse Varn" })).toBeNull();
});

test("switching_timeline_reloads_the_sidebar", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await within(sidebar()).findByRole("button", { name: "Characters 2" });
  fireEvent.change(await screen.findByLabelText("Timeline"), { target: { value: "alt" } });
  expect(await within(sidebar()).findByRole("button", { name: "Characters 1" })).toBeTruthy();
  expect(invoke).toHaveBeenCalledWith("list_categories", { timeline: "alt" });
});

test("filter_narrows_the_sidebar_entries", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.click(await within(sidebar()).findByRole("button", { name: "Characters 2" }));
  await within(sidebar()).findByRole("button", { name: "Oren the Elder" });
  fireEvent.change(screen.getByLabelText("Filter entries"), { target: { value: "ilse" } });
  expect(within(sidebar()).queryByRole("button", { name: "Oren the Elder" })).toBeNull();
  expect(within(sidebar()).getByRole("button", { name: "Ilse Varn" })).toBeTruthy();
});

test("an_empty_universe_invites_the_first_type", async () => {
  categories = [];
  render(<Workspace universe={vael} onClose={() => {}} />);
  expect(await screen.findByText(/No entity types yet/)).toBeTruthy();
});

test("close_button_calls_onClose", async () => {
  const onClose = vi.fn();
  render(<Workspace universe={vael} onClose={onClose} />);
  fireEvent.click(screen.getByRole("button", { name: "Close universe" }));
  await vi.waitFor(() => expect(onClose).toHaveBeenCalled());
});

test("overview_cards_open_a_category_page_whose_entries_open_articles", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.click(await screen.findByRole("button", { name: "2 Characters" }));
  expect((await screen.findByRole("heading", { level: 1, name: "Characters" })).textContent).toBe("Characters");
  expect(within(openPages()).getByRole("button", { name: "Characters" })).toBeTruthy();
  const page = screen.getByRole("article");
  expect(within(page).getByText("Queen of Saltmarch")).toBeTruthy();
  fireEvent.click(await within(page).findByRole("button", { name: /^Oren the Elder/ }));
  expect(within(openPages()).getByRole("button", { name: "Oren the Elder" })).toBeTruthy();
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("get_entry", { timeline: "canon", id: "oren" }));
});

test("a_late_answer_for_the_previous_timeline_does_not_overwrite_the_current_one", async () => {
  let releaseCanon: (v: Category[]) => void = () => {};
  const base = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: Record<string, string>) =>
    cmd === "list_categories" && args.timeline === "canon" ? new Promise((r) => (releaseCanon = r)) : base(cmd, args),
  );
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.change(await screen.findByLabelText("Timeline"), { target: { value: "alt" } });
  expect(await within(sidebar()).findByRole("button", { name: "Characters 1" })).toBeTruthy();
  await act(async () => releaseCanon(categories));
  expect(within(sidebar()).getByRole("button", { name: "Characters 1" })).toBeTruthy();
});

test("entry_lists_are_kept_per_timeline", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.click(await within(sidebar()).findByRole("button", { name: "Characters 2" }));
  await within(sidebar()).findByRole("button", { name: "Oren the Elder" });
  fireEvent.change(screen.getByLabelText("Timeline"), { target: { value: "alt" } });
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("list_entries", { timeline: "alt", typeId: "person" }));
});

test("the_filter_searches_collapsed_categories_too", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await within(sidebar()).findByRole("button", { name: "Places 1" });
  fireEvent.change(screen.getByLabelText("Filter entries"), { target: { value: "salt" } });
  expect(await within(sidebar()).findByRole("button", { name: "Saltmarch" })).toBeTruthy();
  expect(within(sidebar()).queryByRole("button", { name: "Oren the Elder" })).toBeNull();
});

test("an_error_clears_when_the_view_changes", async () => {
  const base = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: Record<string, string>) =>
    cmd === "get_entry" && args.id === "ilse" ? Promise.reject({ kind: "Db", message: "disk hiccup" }) : base(cmd, args),
  );
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  expect((await screen.findByRole("alert")).textContent).toContain("disk hiccup");
  fireEvent.click(within(openPages()).getByRole("button", { name: "Overview" }));
  expect(screen.queryByRole("alert")).toBeNull();
});

const h1 = () => screen.getByRole("heading", { level: 1 }).textContent;

test("back_and_forward_walk_the_pages_visited", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  await screen.findByRole("article");
  fireEvent.click(await within(screen.getByRole("complementary", { name: "Details" })).findByRole("button", { name: "Saltmarch" }));
  await screen.findByRole("heading", { level: 1, name: "Saltmarch" });
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  expect(await screen.findByRole("heading", { level: 1, name: "Ilse Varn" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  expect(h1()).toBe("Vael");
  fireEvent.click(screen.getByRole("button", { name: "Forward" }));
  expect(await screen.findByRole("heading", { level: 1, name: "Ilse Varn" })).toBeTruthy();
});

test("visiting_a_new_page_after_going_back_drops_the_forward_pages", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  await screen.findByRole("article");
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  fireEvent.click(within(sidebar()).getByRole("button", { name: "Oren the Elder" }));
  expect(screen.getByRole("button", { name: "Forward" }).getAttribute("aria-disabled")).toBe("true");
});

test("back_reopens_a_closed_tab", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  await screen.findByRole("article");
  fireEvent.click(screen.getByRole("button", { name: "Close Ilse Varn" }));
  expect(h1()).toBe("Vael");
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  expect(within(openPages()).getByRole("button", { name: "Ilse Varn" })).toBeTruthy();
  expect(await screen.findByRole("heading", { level: 1, name: "Ilse Varn" })).toBeTruthy();
});

test("alt_arrows_and_mouse_side_buttons_navigate", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  await screen.findByRole("article");
  fireEvent.keyDown(window, { key: "ArrowLeft", altKey: true });
  expect(h1()).toBe("Vael");
  fireEvent.keyDown(window, { key: "ArrowRight", altKey: true });
  expect(await screen.findByRole("heading", { level: 1, name: "Ilse Varn" })).toBeTruthy();
  fireEvent.mouseUp(window, { button: 3 });
  expect(h1()).toBe("Vael");
  fireEvent.mouseUp(window, { button: 4 });
  expect(await screen.findByRole("heading", { level: 1, name: "Ilse Varn" })).toBeTruthy();
});

test("the_overview_has_no_details_panel_and_lists_universe_facts_on_the_page", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await within(sidebar()).findByRole("button", { name: "Characters 2" });
  expect(screen.queryByRole("complementary", { name: "Details" })).toBeNull();
  expect(screen.getByRole("article").textContent).toContain("F:/Worlds/Vael");
});

test("the_details_panel_can_be_hidden_and_the_choice_is_remembered", async () => {
  const first = render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  await screen.findByRole("complementary", { name: "Details" });
  fireEvent.click(screen.getByRole("button", { name: "Hide details panel" }));
  expect(screen.queryByRole("complementary", { name: "Details" })).toBeNull();
  first.unmount();
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  await screen.findByRole("article");
  expect(screen.queryByRole("complementary", { name: "Details" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Show details panel" }));
  expect(screen.getByRole("complementary", { name: "Details" })).toBeTruthy();
});

// Entity types (#8).
const typeInfo = (id: string, name: string) => ({
  id,
  key: id,
  name,
  parent_type_id: null,
  schema_version: 1,
  fields: [],
  inherited: [],
  entry_count: 0,
  child_count: 0,
});

test("new_type_creates_it_reloads_the_sidebar_and_opens_its_editor", async () => {
  const base = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: Record<string, string>) => {
    if (cmd === "create_type") {
      categories = [...categories, { type_id: "faction", key: "factions", name: "Factions", count: 0, parent_type_id: null }];
      return Promise.resolve(typeInfo("faction", "Factions"));
    }
    if (cmd === "get_type") return Promise.resolve(typeInfo(args.id, "Factions"));
    return base(cmd, args);
  });
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.click(await within(sidebar()).findByRole("button", { name: "New type" }));
  fireEvent.change(screen.getByLabelText("New type name"), { target: { value: "Factions" } });
  fireEvent.change(screen.getByLabelText("New type inherits from"), { target: { value: "person" } });
  fireEvent.click(screen.getByRole("button", { name: "Create type" }));
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("create_type", { name: "Factions", parent: "person" }));
  expect(await within(sidebar()).findByRole("button", { name: /^Factions/ })).toBeTruthy();
  expect(within(openPages()).getByRole("button", { name: "Edit Factions", current: "page" })).toBeTruthy();
  expect(await screen.findByLabelText("Type name")).toBeTruthy();
});

test("edit_type_opens_from_the_category_page", async () => {
  const base = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: Record<string, string>) =>
    cmd === "get_type" ? Promise.resolve(typeInfo("person", "Characters")) : base(cmd, args),
  );
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.click(await screen.findByRole("button", { name: "2 Characters" }));
  fireEvent.click(await screen.findByRole("button", { name: "Edit type" }));
  expect(within(openPages()).getByRole("button", { name: "Edit Characters", current: "page" })).toBeTruthy();
  expect(((await screen.findByLabelText("Type name")) as HTMLInputElement).value).toBe("Characters");
  expect(invoke).toHaveBeenCalledWith("get_type", { id: "person" });
});

test("deleting_a_type_closes_its_tabs_and_reloads_the_sidebar", async () => {
  const base = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: Record<string, string>) => {
    if (cmd === "get_type") return Promise.resolve(typeInfo("place", "Places"));
    if (cmd === "delete_type") {
      categories = categories.filter((c) => c.type_id !== "place");
      return Promise.resolve();
    }
    return base(cmd, args);
  });
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.click(await screen.findByRole("button", { name: "1 Places" }));
  fireEvent.click(await screen.findByRole("button", { name: "Edit type" }));
  fireEvent.click(await screen.findByRole("button", { name: "Delete type" }));
  await vi.waitFor(() => expect(within(sidebar()).queryByRole("button", { name: /^Places/ })).toBeNull());
  expect(within(openPages()).queryByRole("button", { name: /Places/ })).toBeNull();
  expect(within(openPages()).getByRole("button", { name: "Overview", current: "page" })).toBeTruthy();
});

const menuNames = () => screen.getAllByRole("menuitem").map((i) => i.textContent!.trim());
const choose = (name: string) => act(async () => void fireEvent.click(screen.getByRole("menuitem", { name })));

test("right_click_menus_offer_what_fits_each_place", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.contextMenu(await screen.findByRole("button", { name: "2 Characters" }));
  expect(menuNames()).toEqual(["Open", "New entry", "Edit type", "Choose a picture…", "Choose a background for all entries of Characters…", "Show the drawn map instead for all entries of Characters"]);
  await choose("Open");
  const card = await within(await screen.findByRole("article")).findByRole("button", { name: /Ilse Varn/ });
  fireEvent.contextMenu(card);
  expect(menuNames()).toEqual(["Open", "Edit", "Show its ties", "Archive (can be restored)", "Choose a picture…", "Choose a background for this entry…"]);
  await choose("Archive (can be restored)");
  expect(invoke).toHaveBeenCalledWith("archive_entry", { id: "ilse" });
  fireEvent.contextMenu(screen.getByRole("heading", { level: 1, name: "Characters" }));
  expect(menuNames()).toEqual(["New entryCtrl+Shift+N", "Edit type", "BackAlt+Left", "All commandsCtrl+Shift+P", "SearchCtrl+Shift+F", "New type", "Light mode", "Close universe", "Choose a picture…", "Choose a background for all entries of Characters…", "Show the drawn map instead for all entries of Characters"]);
});

test("edit_from_a_sidebar_line_opens_that_entry_for_editing", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.click(await within(sidebar()).findByRole("button", { name: "Characters 2" }));
  fireEvent.contextMenu(await within(sidebar()).findByRole("button", { name: "Ilse Varn" }));
  await choose("Edit");
  expect(await screen.findByRole("button", { name: "Done" })).toBeTruthy();
  fireEvent.contextMenu(openPages());
  expect(menuNames()).toContain("Done editingCtrl+Shift+E");
  expect(menuNames()).not.toContain("Archive (can be restored)");
});

test("ctrl_shift_f_opens_the_search_over_the_page", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await within(sidebar()).findByRole("button", { name: /^Characters/ });
  expect(screen.queryByRole("dialog", { name: "Search" })).toBeNull();
  fireEvent.keyDown(window, { key: "F", ctrlKey: true, shiftKey: true });
  expect(screen.getByRole("dialog", { name: "Search" })).toBeTruthy();
  fireEvent.keyDown(screen.getByLabelText("Search everything"), { key: "Escape" });
  expect(screen.queryByRole("dialog", { name: "Search" })).toBeNull();
});

test("history_opens_from_the_page_and_escape_closes_it", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  await screen.findByRole("article");
  const plain = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: Record<string, string>) => {
    if (cmd === "entry_history") return Promise.resolve([{ seq: 2, changed_at: "2026-01-02T10:00:00.000Z", changes: ["Name"] }, { seq: 1, changed_at: "2026-01-01T10:00:00.000Z", changes: ["Created"] }]);
    return plain(cmd, args);
  });
  fireEvent.click(screen.getByRole("button", { name: "History" }));
  const dialog = await screen.findByRole("dialog", { name: "History of Ilse Varn" });
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("past_entry", expect.objectContaining({ seq: 1 })));
  fireEvent.keyDown(dialog, { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("typing_right_after_a_restore_starts_from_the_restored_text", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  await screen.findByRole("article");
  const plain = invoke.getMockImplementation()!;
  const restored = { ...(await plain("get_entry", { timeline: "canon", id: "ilse" })), summary: "Restored" };
  const past = { ...restored, tags: [], aliases: [] };
  invoke.mockImplementation((cmd: string, args: Record<string, string>) => {
    if (cmd === "entry_history") return Promise.resolve([2, 1].map((seq) => ({ seq, changed_at: `2026-01-0${seq}T10:00:00.000Z`, changes: ["Summary"] })));
    if (cmd === "past_entry") return Promise.resolve(past);
    if (cmd === "restore_revision") return Promise.resolve({ entry: restored, problems: [] });
    if (cmd === "get_entry") return new Promise(() => {}); // the reload takes its time
    return plain(cmd, args);
  });
  fireEvent.click(screen.getByRole("button", { name: "History" }));
  await vi.waitFor(() => expect(document.querySelector(".past-values")).toBeTruthy());
  fireEvent.click(screen.getByRole("button", { name: /Restore this version/ }));
  await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(document.querySelector(".lede")!.textContent).toBe("Restored");
});

test("refused_words_do_not_come_back_over_a_restored_version", async () => {
  const plain = invoke.getMockImplementation()!;
  const restored = { ...ilse, sources: "Restored" };
  const sent: unknown[] = [];
  let done = false;
  invoke.mockImplementation((cmd: string, args: Record<string, string>) => {
    if (cmd === "update_entry") return sent.push(args.patch), Promise.reject({ kind: "Refused", message: "Not that" });
    if (cmd === "entry_history") return Promise.resolve([2, 1].map((seq) => ({ seq, changed_at: `2026-01-0${seq}T10:00:00.000Z`, changes: ["Sources"] })));
    if (cmd === "past_entry") return Promise.resolve(restored);
    if (cmd === "restore_revision") return (done = true), Promise.resolve({ entry: restored, problems: [] });
    if (cmd === "get_entry" && args.id === "ilse" && done) return Promise.resolve(restored);
    return plain(cmd, args);
  });
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  await screen.findByRole("article");
  fireEvent.click(screen.getByRole("button", { name: "Edit" }));
  const box = () => screen.getByRole("textbox", { name: "Sources" }) as HTMLTextAreaElement;
  fireEvent.change(box(), { target: { value: "REFUSED" } });
  fireEvent.blur(box());
  await vi.waitFor(() => expect(document.querySelector(".save-status")!.textContent).toContain("Not that"));
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  await vi.waitFor(() => expect(screen.getByText("REFUSED")).toBeTruthy());
  fireEvent.click(screen.getByRole("button", { name: "History" }));
  await vi.waitFor(() => expect(document.querySelector(".past-values")).toBeTruthy());
  fireEvent.click(screen.getByRole("button", { name: /Restore this version/ }));
  await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(screen.getByText("Restored")).toBeTruthy();
  expect(screen.queryByText("REFUSED")).toBeNull();
  expect(document.querySelector(".save-status")!.textContent).not.toContain("Not that");
  await openEntry("Places", "Saltmarch");
  await act(async () => {});
  expect(sent).toEqual([{ sources: "REFUSED" }]);
});

test("shortcuts_and_the_command_list_reach_the_same_commands", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  await screen.findByRole("article");
  fireEvent.keyDown(window, { key: "p", ctrlKey: true, shiftKey: true });
  const names = within(screen.getByRole("dialog", { name: "All commands" })).getAllByRole("option").map((o) => o.textContent);
  expect(names[0]).toContain("Undo");
  expect(names.some((n) => n!.includes("New entry in Characters") && n!.includes("Ctrl+Shift+N"))).toBe(true);
  fireEvent.keyDown(window, { key: "w", ctrlKey: true }); // not under a dialog
  fireEvent.keyDown(screen.getByRole("combobox", { name: "Find a command" }), { key: "Escape" });
  expect(within(openPages()).getByRole("button", { name: "Ilse Varn" })).toBeTruthy();
  fireEvent.keyDown(window, { key: "e", ctrlKey: true, shiftKey: true });
  expect(screen.getByRole("textbox", { name: "Name" })).toBeTruthy();
  fireEvent.keyDown(window, { key: "w", ctrlKey: true });
  expect(within(openPages()).queryByRole("button", { name: "Ilse Varn" })).toBeNull();
});

test("undo_outside_text_boxes_restores_the_save_before_and_says_what", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  await screen.findByRole("article");
  const plain = invoke.getMockImplementation()!;
  const now = await plain("get_entry", { timeline: "canon", id: "ilse" });
  invoke.mockImplementation((cmd: string, args: Record<string, string>) => {
    if (cmd === "entry_history") return Promise.resolve([2, 1].map((seq) => ({ seq, changed_at: "", changes: ["Summary"] })));
    if (cmd === "get_entry") return Promise.resolve({ ...now, own_version: true });
    if (cmd === "restore_revision") return Promise.resolve({ entry: { ...now, own_version: true, summary: "As before" }, problems: [] });
    return plain(cmd, args);
  });
  const filter = screen.getByLabelText("Filter entries");
  fireEvent.keyDown(filter, { key: "z", ctrlKey: true });
  fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
  await screen.findByText("Undone: Summary");
  await waitFor(() => expect(document.querySelector(".lede")!.textContent).toBe("As before"));
  expect(invoke.mock.calls.filter((c) => c[0] === "restore_revision")).toEqual([["restore_revision", { timeline: "canon", id: "ilse", seq: 1, archiving: true }]]);
});

test("a_held_key_counts_once_and_an_open_menu_keeps_the_keys", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await openEntry("Characters", "Ilse Varn");
  await screen.findByRole("article");
  fireEvent.keyDown(window, { key: "n", ctrlKey: true, shiftKey: true, repeat: true });
  expect(invoke.mock.calls.some((c) => c[0] === "create_entry")).toBe(false);
  fireEvent.contextMenu(openPages());
  fireEvent.keyDown(window, { key: "p", ctrlKey: true, shiftKey: true });
  expect(screen.queryByRole("dialog", { name: "All commands" })).toBeNull();
});
