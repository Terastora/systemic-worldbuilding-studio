import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Related } from "./bindings/Related";
import type { RelationshipType } from "./bindings/RelationshipType";
import { openPages } from "./testing";
import Workspace from "./Workspace";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 6, created_at: "2026-12-21T00:00:00Z", archived: false };
const land = { id: "land", type_id: "holding", type_name: "Holding", name: "Orrenmark", summary: "", calculated: [], body_md: "A kingdom.", canon_status: "canon", canon_label: "Canon", attributes: "{}", dates_meta: "{}", dates_unread: [], linked_from: [], archived_links: [], box_caption: "", sources: "", author_notes: "", links: [], archived: false, own_version: true, aliases: [], tags: [] };
const reign: RelationshipType = {
  id: "reign", key: "reign", name: "Reign", forward_label: "rules", inverse_label: "ruled by", wording: { forward_past: "ruled", inverse_past: "ruled by", by_field: null },
  directed: true, acyclic: false, source_must_exist: false, target_must_exist: false, allowed_source_types: [], allowed_target_types: [], max_sources: 1, max_targets: null,
  fields: [{ id: "f1", key: "seat", label: "Seat", kind: "text", required: false, indexed: false, min: null, max: null, pattern: null, options: [], target_type: null }], used: 5,
};
/** As the core places a day of a year of 365 days. */
const at = (year: number, day = 1) => ({ at: year + (day - 1) / 365, year: String(year), exact: String(year * 365 + day).padStart(9, "0") });
const line = (id: string, name: string, more: Partial<Related> = {}): Related => ({
  id: `r-${id}`, kind: "reign", inverse: true, phrase: "ruled by", other: { id, name, type_name: "Noble", archived: false },
  from: "", to: "", from_lo: null, from_hi: null, to_lo: null, to_hi: null, strength: null, status: "", canon_status: "canon", source: "", notes: "", metadata: "{}",
  claimed_by: null, own_version: true, removed: false, problems: [], ...more,
});
const dated = (a: number, b: number) => ({ from: `year ${a}`, to: `year ${b}`, from_lo: at(a), from_hi: at(a), to_lo: at(b), to_hi: at(b) });
let related: Related[];
beforeEach(() => {
  localStorage.clear();
  related = [
    line("a", "Aldric I", { ...dated(987, 1019), from: "between year 987 and year 988", from_hi: at(988) }),
    line("b", "Osric", dated(1019, 1042)),
    line("c", "Edda", { ...dated(1042, 1101), metadata: '{"seat":"Orrenkeep"}', problems: [{ key: "dates", message: "This lasts longer than Edda" }] }),
    line("d", "Robin Vail", { ...dated(1077, 1079), canon_status: "disputed", claimed_by: { id: "h", name: "House Vail", type_name: "House", archived: false }, notes: "Contested.", source: "Chronicle, leaf 12", status: "in name only", strength: 3 }),
    line("e", "Maud", { phrase: "sworn to", other: { id: "e", name: "", type_name: "Noble", archived: true }, metadata: "not json" }),
    line("f", "Old Keep", { phrase: "ruled", removed: true }),
  ];
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: Record<string, string> = {}) =>
    ({
      list_timelines: [{ id: "canon", name: "Canon", parent_id: null }],
      list_categories: [{ type_id: "holding", key: "holding", name: "Holding", count: 1 }],
      list_entries: [{ id: "land", name: "Orrenmark", summary: "", aliases: [] }],
      get_entry: args.id === "land" ? land : { ...land, id: args.id, name: "Aldric I" },
      list_canon_statuses: [{ key: "canon", label: "Canon" }, { key: "disputed", label: "Disputed" }],
      list_pictures: {}, relationship_types: [reign], relationships: related,
    })[cmd],
  );
});
afterEach(cleanup);

const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 20))));
const sidebar = () => screen.getByRole("navigation", { name: "Encyclopedia" });
const open = async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await settle();
  fireEvent.click(within(sidebar()).getByRole("button", { name: /^Holding/ }));
  await settle();
  fireEvent.click(within(sidebar()).getByRole("button", { name: "Orrenmark" }));
  await settle();
};
const section = () => screen.getByRole("region", { name: "Relationships" });
const row = (name: string) => within(section()).getByRole("button", { name }).closest("li")!;

test("lines_are_grouped_by_phrase_with_everything_they_carry", async () => {
  await open();
  expect(invoke).toHaveBeenCalledWith("relationships", { timeline: "canon", entry: "land" });
  expect(within(section()).getAllByRole("heading").map((h) => h.textContent)).toEqual(["Relationships", "sworn to", "ruled by"]);
  expect(row("Osric").textContent).toContain("year 1019 to year 1042");
  expect(row("Osric").textContent).not.toContain("Canon");
  expect(row("Edda").textContent).toContain("This lasts longer than Edda");
  expect(row("Edda").textContent).toContain("Seat: Orrenkeep");
  for (const words of ["Disputed", "Claimed by House Vail", "Contested.", "Source: Chronicle, leaf 12", "in name only", "Steady"]) expect(row("Robin Vail").textContent).toContain(words);
  expect(row("(no name)").className).toContain("archived");
  expect(row("(no name)").textContent).toContain("in the archive");
  expect(within(section()).getByText(/Old Keep/).closest("li")!.textContent).toContain("not in this timeline");
  expect(within(section()).queryByRole("button", { name: /Add|Edit|Bring back/ })).toBeNull();
});

test("undo_takes_back_a_relationship_where_the_entry_comes_from_elsewhere_and_reads_them_again", async () => {
  const before = invoke.getMockImplementation()!;
  const inherited = { ...land, own_version: false };
  invoke.mockImplementation(async (cmd: string, args: Record<string, string>) => {
    if (cmd === "get_entry") return inherited;
    if (cmd === "entry_history") return [2, 1].map((seq) => ({ seq, changed_at: "2026-01-01T00:00:00Z", changes: ["Relationships"] }));
    if (cmd === "restore_revision") {
      related = related.filter((r) => r.other.name !== "Osric");
      return { entry: inherited, problems: [], relationships_changed: true };
    }
    return before(cmd, args);
  });
  await open();
  expect(row("Osric")).toBeTruthy();
  fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
  await screen.findByText("Undone: Relationships");
  await settle();
  expect(within(section()).queryByRole("button", { name: "Osric" })).toBeNull();
});

test("a_damaged_kind_is_pointed_out_on_its_lines_and_in_the_sidebar", async () => {
  reign.damaged = "The kind of relationship Reign is damaged: bad rules";
  related = [line("a", "Aldric I", { problems: [{ key: "kind", message: reign.damaged }] })];
  await open();
  expect(row("Aldric I").textContent).toContain(reign.damaged);
  expect(within(within(sidebar()).getByRole("button", { name: /^Reign/ })).getByRole("img", { name: "damaged" })).toBeTruthy();
  delete reign.damaged;
});

const block = () => section().querySelector<HTMLElement>(".rel-block")!;
const bar = (name: string) => row(name).querySelector<HTMLElement>(".track b")!;
const years = (name: string) => row(name).querySelector<HTMLElement>(".rel-when")!;
const left = (name: string) => parseFloat(bar(name).style.left);
const width = (name: string) => parseFloat(bar(name).style.width);

test("three_dated_lines_are_one_block_with_a_bar_on_each", async () => {
  await open();
  expect(within(block()).getByRole("heading", { level: 2 }).textContent).toBe("ruled by");
  expect(block().querySelector("header small")!.textContent).toBe("4 nobles");
  expect(block().querySelector(".axis")!.textContent).toBe("9871101");
  expect(within(block()).getAllByRole("listitem").length).toBe(4);
  // One scale for all.
  expect(left("Aldric I")).toBe(0);
  expect(left("Osric")).toBeGreaterThan(20);
  expect(left("Edda") + width("Edda")).toBeCloseTo(100);
  // Decoration: the years say it.
  for (const el of block().querySelectorAll(".track, .axis")) expect(el.getAttribute("aria-hidden")).toBe("true");
  expect(bar("Aldric I").className).toContain("from-unsure");
  expect(bar("Robin Vail").className).toContain("claim");
  expect(bar("Osric").className).toBe("");
});

test("the_other_groups_share_one_list_without_bars", async () => {
  await open();
  const plain = section().querySelector<HTMLElement>(".rel-plain")!;
  expect(within(plain).getByRole("heading", { level: 2 }).textContent).toBe("Relationships");
  expect(within(plain).getAllByRole("heading", { level: 3 }).map((h) => h.textContent)).toEqual(["sworn to"]);
  expect(plain.querySelector(".track")).toBeNull();
});

test("years_are_short_and_the_full_dates_are_there_for_keyboard_and_screen_reader", async () => {
  await open();
  expect(years("Aldric I").querySelector("[aria-hidden]")!.textContent).toBe("987/988 – 1019");
  expect(years("Aldric I").querySelector(".rel-full")!.textContent).toBe("between year 987 and year 988 to year 1019");
  expect(years("Aldric I").title).toBe("between year 987 and year 988 to year 1019");
  expect(years("Aldric I").tabIndex).toBe(0);
});

test("open_ends_are_said_in_words_and_dates_of_one_year_in_full", async () => {
  related = [
    line("a", "Aldric I", { from: "year 1077", from_lo: at(1077), from_hi: at(1077) }),
    line("b", "Osric", { to: "year 1019", to_lo: at(1019), to_hi: at(1019) }),
    line("c", "Edda", { from: "year 1077 day 2", to: "year 1077 day 90", from_lo: at(1077, 2), from_hi: at(1077, 2), to_lo: at(1077, 90), to_hi: at(1077, 90) }),
  ];
  await open();
  const short = (name: string) => years(name).querySelector("[aria-hidden]")!.textContent;
  expect(short("Aldric I")).toBe("from 1077");
  expect(short("Osric")).toBe("until 1019");
  expect(short("Edda")).toBe("year 1077 day 2 – year 1077 day 90");
  // An open end runs to the edge and fades, with room to show however late it starts.
  expect(bar("Aldric I").className).toContain("open-end");
  expect(bar("Osric").className).toContain("open-start");
  expect(width("Aldric I")).toBeGreaterThan(5);
  expect(left("Aldric I") + width("Aldric I")).toBeCloseTo(100);
});

test("an_undated_line_stays_in_its_block_without_a_bar", async () => {
  related = [line("a", "Aldric I", dated(1, 2)), line("b", "Osric", dated(2, 3)), line("c", "Edda", dated(3, 4)), line("d", "Maud")];
  await open();
  expect(row("Maud").closest(".rel-block")).toBeTruthy();
  expect(row("Maud").querySelector(".track")).toBeNull();
});

test("types_are_shown_only_where_they_tell_something", async () => {
  related = [line("a", "Aldric I", dated(1, 2)), line("b", "Osric", dated(2, 3)), line("c", "Vail", { ...dated(3, 4), other: { id: "c", name: "Vail", type_name: "House", archived: false } }), line("d", "Keep", { phrase: "holds" })];
  await open();
  expect(block().querySelector("header small")!.textContent).toBe("3 entries");
  expect(row("Vail").querySelector(".rel-type")!.textContent).toBe("House");
  // In the list: said to a screen reader and on pointing, not written.
  expect(row("Keep").querySelector(".rel-type")).toBeNull();
  expect(row("Keep").querySelector(".sr-only")!.textContent).toBe("Noble");
  expect(within(row("Keep")).getByRole("button").title).toBe("Noble");
  cleanup();
  related = [line("a", "Vail", { phrase: "holds" }), line("b", "Vail", { phrase: "sworn to" })];
  await open();
  expect([...section().querySelectorAll(".rel-type")].map((t) => t.textContent)).toEqual(["Noble", "Noble"]);
});

test("right_click_anywhere_on_a_row_gives_that_lines_menu", async () => {
  await open();
  fireEvent.contextMenu(bar("Osric"));
  expect(screen.getAllByRole("menuitem")[0].textContent!.trim()).toBe("Open Osric");
  expect(screen.getByRole("menu").querySelector("small")!.textContent).toBe("ruled by Osric");
});

test("a_link_to_itself_is_plain_text", async () => {
  related = [line("land", "Orrenmark")];
  await open();
  expect(within(section()).queryByRole("button", { name: "Orrenmark" })).toBeNull();
  expect(section().querySelector(".rel-name")!.textContent).toContain("Orrenmark");
});

test("deleting_a_kind_from_the_sidebar_keeps_the_focus_there", async () => {
  await open();
  const kind = within(sidebar()).getByRole("button", { name: "Reign 5" });
  kind.focus();
  fireEvent.contextMenu(kind);
  fireEvent.click(screen.getByRole("menuitem", { name: "Delete kind" }));
  await settle();
  expect(document.activeElement).toBe(within(sidebar()).getByRole("button", { name: "New kind of relationship" }));
});

test("unsaved_kind_edits_stay_until_the_tab_is_closed", async () => {
  await open();
  const name = () => screen.getByLabelText<HTMLInputElement>("Name of this kind");
  const openKind = async () => (fireEvent.click(within(sidebar()).getByRole("button", { name: "Reign 5" })), await settle());
  await openKind();
  fireEvent.change(name(), { target: { value: "Rule" } });
  fireEvent.click(within(openPages()).getByRole("button", { name: "Orrenmark" }));
  await settle();
  await openKind();
  expect(name().value).toBe("Rule");
  fireEvent.click(within(openPages()).getByRole("button", { name: "Close Edit Reign" }));
  await settle();
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Discard changes" }));
  await settle();
  await openKind();
  expect(name().value).toBe("Reign");
});

test("two_dated_lines_get_no_bars_and_none_at_all_no_section", async () => {
  related = [line("a", "Aldric I", dated(1, 2)), line("b", "Osric", dated(2, 3))];
  await open();
  expect(section().querySelector(".track")).toBeNull();
  cleanup();
  related = [];
  await open();
  expect(screen.queryByRole("region", { name: "Relationships" })).toBeNull();
});

test("a_name_opens_the_other_entry", async () => {
  await open();
  fireEvent.click(within(section()).getByRole("button", { name: "Aldric I" }));
  await settle();
  expect(within(openPages()).getByRole("button", { name: "Aldric I", current: "page" })).toBeTruthy();
});

test("right_click_on_a_line_offers_the_other_entry_and_the_kind", async () => {
  await open();
  fireEvent.contextMenu(row("Osric"));
  const items = screen.getAllByRole("menuitem").map((i) => i.textContent!.trim());
  expect(items).toEqual(["Open Osric", "Edit Osric", "Ties of Osric", "Archive Osric", "See the world then: year 1019", "See the world then: year 1042", "Edit this relationship…", "Add another “ruled by”…", "Add a relationship…", "Remove this relationship", "Edit the kind “Reign”", "Choose a picture…", "Choose a background for this entry…"]);
  expect(screen.getByRole("menu").querySelector("small")!.textContent).toBe("ruled by Osric");
  fireEvent.click(screen.getByRole("menuitem", { name: /Edit the kind/ }));
  await settle();
  expect(within(openPages()).getByRole("button", { name: "Edit Reign", current: "page" })).toBeTruthy();
});

test("the_sidebar_lists_kinds_with_counts_and_their_menu", async () => {
  await open();
  const kind = within(sidebar()).getByRole("button", { name: "Reign 5" });
  fireEvent.contextMenu(kind);
  expect(screen.getAllByRole("menuitem").map((i) => i.textContent!.trim()).slice(0, 3)).toEqual(["Open", "Make a similar kind", "New kind of relationship"]);
  fireEvent.click(screen.getByRole("menuitem", { name: "Delete kind" }));
  await settle();
  expect(invoke).toHaveBeenCalledWith("delete_relationship_type", { id: "reign" });
  // Deleting from the sidebar leaves the author where they were.
  expect(within(openPages()).getByRole("button", { name: "Orrenmark", current: "page" })).toBeTruthy();
  fireEvent.click(within(sidebar()).getByRole("button", { name: "New kind of relationship" }));
  await settle();
  expect(screen.getByRole("heading", { name: "New kind of relationship", level: 1 })).toBeTruthy();
});

test("a_similar_kind_starts_from_a_kind_and_does_not_replace_one_begun", async () => {
  await open();
  const similar = async () => {
    fireEvent.contextMenu(within(sidebar()).getByRole("button", { name: "Reign 5" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Make a similar kind" }));
    await settle();
  };
  // Also when the new kind's page is already open on its ready-made ones.
  fireEvent.click(within(sidebar()).getByRole("button", { name: "New kind of relationship" }));
  await settle();
  await similar();
  const name = () => screen.getByLabelText<HTMLInputElement>("Name of this kind");
  expect(name().value).toBe("Reign (similar)");
  expect(screen.getByRole("button", { name: "Make this kind" })).toBeTruthy();
  fireEvent.change(name(), { target: { value: "Regency" } });
  await similar();
  expect(name().value).toBe("Regency");
  expect(screen.getByText(/There is a new kind that isn't saved yet/)).toBeTruthy();
});
