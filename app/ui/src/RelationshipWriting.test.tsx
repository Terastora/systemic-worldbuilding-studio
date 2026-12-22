import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Related } from "./bindings/Related";
import type { RelationshipType } from "./bindings/RelationshipType";
import { openPages } from "./testing";
import Workspace from "./Workspace";

// Adding, editing and removing relationships (#21), against a small stand-in for the core.
const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 6, created_at: "2026-12-21T00:00:00Z", archived: false };
const land = { id: "land", type_id: "holding", type_name: "Holding", name: "Orrenmark", summary: "", body_md: "A kingdom.", canon_status: "canon", canon_label: "Canon", attributes: "{}", dates_meta: "{}", linked_from: [], links: [], archived: false, own_version: true, aliases: [], tags: [] };
const kind = (id: string, forward: string, inverse: string, source: string[], target: string[], more: Partial<RelationshipType> = {}): RelationshipType => ({
  id, key: id, name: id, forward_label: forward, inverse_label: inverse, wording: { forward_past: "", inverse_past: "", by_field: null }, directed: true, acyclic: false,
  source_must_exist: false, target_must_exist: false, allowed_source_types: source, allowed_target_types: target, max_sources: null, max_targets: null, fields: [], used: 1, ...more,
});
const seat = { id: "f1", key: "seat", label: "Seat", kind: "text" as const, required: false, indexed: false, min: null, max: null, pattern: null, options: [], target_type: null };
const kinds = [kind("reign", "rules", "ruled by", ["noble"], ["holding"], { fields: [seat] }), kind("liege", "liege of", "vassal of", ["noble"], ["noble"])];
const line = (id: string, name: string, year: number, more: Partial<Related> = {}): Related => ({
  id: `r-${id}`, kind: "reign", inverse: true, phrase: "ruled by", other: { id, name, type_name: "Noble", archived: false },
  from: `year ${year}`, to: `year ${year + 5}`, from_lo: year * 365, from_hi: year * 365, to_lo: (year + 5) * 365, to_hi: (year + 5) * 365,
  strength: null, status: "", canon_status: "canon", source: "", notes: "", metadata: "{}", claimed_by: null, own_version: true, removed: false, problems: [], ...more,
});
let store: Related[];
/** Set by a test to answer (or refuse) a command itself; undefined: the stand-in does. */
let instead: (cmd: string, args: Record<string, unknown>) => unknown;
beforeEach(() => {
  localStorage.clear();
  instead = () => undefined;
  store = [line("a", "Aldric", 900), line("b", "Osric", 950), line("c", "Edda", 1000)];
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: Record<string, unknown> = {}) => {
    const own = instead(cmd, args);
    if (own !== undefined) return own;
    switch (cmd) {
      case "relationships":
        return args.entry === "land" ? store.map((r) => ({ ...r })) : [];
      case "update_relationship": {
        const at = store.findIndex((r) => r.id === args.id);
        store[at] = { ...store[at], ...(args.patch as Partial<Related>) };
        return store[at];
      }
      case "add_relationship": {
        const added = line(args.other as string, args.other === "new" ? "Bo" : "Maud", 0, { id: "r-new", from: "", to: "", from_lo: null, from_hi: null, to_lo: null, to_hi: null });
        store.push(added);
        return added;
      }
      case "remove_relationship":
        store = store.filter((r) => r.id !== args.id);
        return null;
      default:
        return (
          {
            list_timelines: [{ id: "canon", name: "Canon", parent_id: null }, { id: "alt", name: "The claimant wins", parent_id: "canon" }],
            list_categories: [{ type_id: "holding", key: "holding", name: "Holding", count: 1 }, { type_id: "noble", key: "noble", name: "Noble", count: 4 }],
            list_entries: [{ id: "land", name: "Orrenmark", summary: "", aliases: [] }],
            get_entry: land,
            update_entry: { entry: land, problems: [] },
            create_entry: { ...land, id: "new", type_id: "noble", name: args.name },
            get_type: { id: args.typeId, key: args.typeId, name: args.typeId, parent_type_id: null, schema_version: 1, fields: [], inherited: [], entry_count: 1, child_count: 0 },
            find_entries: [{ id: "maud", name: "Maud", summary: "", type_name: "Noble", aliases: [] }],
            list_canon_statuses: [{ key: "canon", label: "Canon" }, { key: "disputed", label: "Disputed" }],
            entry_history: [2, 1].map((seq) => ({ seq, changed_at: "2026-01-01T00:00:00Z", changes: ["Relationships"] })),
            restore_revision: { entry: land, problems: [], relationships_changed: true },
            calendar_year_days: 365, list_pictures: {}, relationship_types: kinds,
          } as Record<string, unknown>
        )[cmd];
    }
  });
});
afterEach(cleanup);

const wait = (ms = 20) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));
const sidebar = () => screen.getByRole("navigation", { name: "Encyclopedia" });
const open = async (onClose = () => {}) => {
  render(<Workspace universe={vael} onClose={onClose} />);
  await wait();
  fireEvent.click(within(sidebar()).getByRole("button", { name: /^Holding/ }));
  await wait();
  fireEvent.click(within(sidebar()).getByRole("button", { name: "Orrenmark" }));
  await wait();
};
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const click = async (name: string | RegExp) => {
  fireEvent.click(button(name));
  await wait();
};
const section = () => screen.getByRole("region", { name: "Relationships" });
const calls = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1] as Record<string, unknown>);
const box = (name: string) => within(section()).getByLabelText<HTMLInputElement>(name);
const type = (name: string, value: string) => fireEvent.change(box(name), { target: { value } });
const openLine = async (name: string) => {
  await click("Edit");
  await click(`Edit: ruled by ${name}`);
};
const names = () => [...section().querySelectorAll(".rel")].map((li) => li.querySelector(".rel-name button, .line .who")!.textContent);

test("a_line_opens_as_a_sentence_and_saves_as_you_type", async () => {
  await open();
  expect(within(section()).queryByRole("button", { name: /Edit:|Add/ })).toBeNull();
  await openLine("Osric");
  expect(document.activeElement).toBe(box("From"));
  type("From", "year 1");
  type("From", "year 12");
  type("Notes", "Crowned early.");
  type("Seat", "Orrenkeep");
  await wait(700);
  const patches = calls("update_relationship");
  expect(patches.length).toBe(1);
  expect(patches[0]).toEqual({ timeline: "canon", entry: "land", id: "r-b", patch: { from: "year 12", notes: "Crowned early.", metadata: '{"seat":"Orrenkeep"}' } });
  expect(screen.getByText("Saved")).toBeTruthy();
  expect(box("Notes").value).toBe("Crowned early.");
  expect(document.activeElement).not.toBe(document.body);
});

test("leaving_a_box_saves_at_once", async () => {
  await open();
  await openLine("Osric");
  type("Source", "Chronicle");
  fireEvent.blur(box("Source"));
  await wait();
  expect(calls("update_relationship")[0].patch).toEqual({ source: "Chronicle" });
});

test("typing_during_a_slow_save_is_neither_lost_nor_overwritten", async () => {
  const answers: (() => void)[] = [];
  instead = (cmd, args) =>
    cmd === "update_relationship"
      ? new Promise((done) =>
          answers.push(() => {
            const at = store.findIndex((r) => r.id === args.id);
            store[at] = { ...store[at], ...(args.patch as Partial<Related>) };
            done(store[at]);
          }),
        )
      : undefined;
  await open();
  await openLine("Osric");
  type("Notes", "One");
  fireEvent.blur(box("Notes"));
  await wait();
  type("Notes", "One two");
  await act(async () => answers[0]());
  await wait();
  expect(box("Notes").value).toBe("One two");
  await wait(600);
  await act(async () => answers[1]());
  await wait();
  expect(box("Notes").value).toBe("One two");
  expect(calls("update_relationship")[1].patch).toEqual({ notes: "One two" });
});

test("a_failed_save_keeps_what_was_typed_and_says_so", async () => {
  instead = (cmd) => (cmd === "update_relationship" ? Promise.reject({ kind: "Refused", message: "the strength must be a number" }) : undefined);
  await open();
  await openLine("Osric");
  type("Notes", "Kept");
  fireEvent.blur(box("Notes"));
  await wait();
  expect(box("Notes").value).toBe("Kept");
  expect(within(section()).getByRole("alert").textContent).toBe("the strength must be a number");
  expect(screen.getByText("Couldn't save: the strength must be a number")).toBeTruthy();
  // Undo would lose it.
  button("Done").focus();
  fireEvent.keyDown(document.activeElement!, { key: "z", ctrlKey: true });
  await wait();
  expect(calls("restore_revision").length).toBe(0);
});

test.each([
  ["closing the universe", () => click(/^Close universe/)],
  ["closing the tab", () => click("Close Orrenmark")],
  ["another page", async () => (fireEvent.click(within(openPages()).getByRole("button", { name: "Overview" })), wait())],
  ["Done", () => click("Done")],
] as [string, () => Promise<unknown>][])("what_was_just_typed_is_saved_on_%s", async (_, leave) => {
  await open();
  await openLine("Osric");
  type("Notes", "Last words");
  await leave();
  expect(calls("update_relationship")[0]?.patch).toEqual({ notes: "Last words" });
});

test("undo_right_after_typing_saves_first", async () => {
  await open();
  await openLine("Osric");
  type("Notes", "x");
  button("Done").focus();
  fireEvent.keyDown(document.activeElement!, { key: "z", ctrlKey: true });
  await wait(100);
  const order = invoke.mock.calls.map((c) => c[0]).filter((c) => c === "update_relationship" || c === "restore_revision");
  expect(order).toEqual(["update_relationship", "restore_revision"]);
});

test("a_line_stays_where_it_is_while_it_is_edited", async () => {
  await open();
  await openLine("Aldric");
  type("From", "year 2000");
  store[0] = { ...store[0], from_lo: 2000 * 365, from_hi: 2000 * 365, phrase: "rules" };
  await wait(700);
  expect(names()).toEqual(["Aldric", "Osric", "Edda"]);
  expect(document.activeElement).not.toBe(document.body);
  expect(within(section()).queryByRole("heading", { name: "rules" })).toBeNull();
  await click("Close");
  // Left: now it goes where its new words put it.
  expect(within(section()).getByRole("heading", { name: "rules" })).toBeTruthy();
});

test("problems_stand_beside_the_box_they_are_about", async () => {
  store[1].problems = [{ key: "from", message: "Can't be read" }, { key: "metadata.seat", message: "Too long" }, { key: "limit", message: "Two at once" }];
  await open();
  await openLine("Osric");
  const described = (name: string) => document.getElementById(box(name).getAttribute("aria-describedby")!)!.textContent;
  expect(described("From")).toBe("Can't be read");
  expect(described("Seat")).toBe("Too long");
  expect(section().textContent).toContain("Two at once");
});

const add = async () => {
  await click("Edit");
  await click("Add a relationship");
};
const who = () => screen.getByRole("combobox", { name: "Who?" });
const name = async (text: string) => {
  fireEvent.change(who(), { target: { value: text } });
  await wait();
};

test("adding_offers_what_fits_then_who_and_opens_the_new_line", async () => {
  await open();
  await add();
  const phrases = within(screen.getByRole("group", { name: "How is it related?" })).getAllByRole("button").map((b) => b.textContent!.trim());
  expect(phrases).toEqual(["ruled by", "New kind…"]);
  expect(document.activeElement).toBe(button("ruled by"));
  await click("ruled by");
  expect(document.activeElement).toBe(who());
  await name("mau");
  expect(calls("find_entries").at(-1)).toEqual({ timeline: "canon", text: "mau", types: ["noble"] });
  fireEvent.keyDown(who(), { key: "Enter" });
  await wait();
  expect(calls("add_relationship")).toEqual([{ timeline: "canon", entry: "land", kind: "reign", inverse: true, other: "maud" }]);
  expect(screen.queryByRole("combobox", { name: "Who?" })).toBeNull();
  expect(document.activeElement).toBe(box("From"));
});

test("enter_before_the_matches_arrive_takes_the_first_and_makes_nothing_new", async () => {
  await open();
  await add();
  await click("ruled by");
  fireEvent.change(who(), { target: { value: "mau" } });
  fireEvent.keyDown(who(), { key: "Enter" });
  await wait();
  expect(calls("create_entry").length).toBe(0);
  expect(calls("add_relationship")[0].other).toBe("maud");
});

test("a_new_entry_can_be_made_on_the_way", async () => {
  await open();
  await add();
  await click("ruled by");
  await name("Bo");
  fireEvent.keyDown(who(), { key: "ArrowDown" });
  fireEvent.keyDown(who(), { key: "Enter" });
  await wait();
  expect(calls("create_entry")).toEqual([{ typeId: "noble", timeline: "canon", name: "Bo" }]);
  expect(calls("add_relationship")[0].other).toBe("new");
});

test("a_refusal_is_shown_in_the_cores_words_and_nothing_is_lost", async () => {
  instead = (cmd) => (cmd === "add_relationship" ? Promise.reject({ kind: "Refused", message: "Not added, because it would run in a circle." }) : undefined);
  await open();
  await add();
  await click("ruled by");
  await name("mau");
  fireEvent.keyDown(who(), { key: "Enter" });
  await wait();
  expect(within(section()).getByRole("alert").textContent).toBe("Not added, because it would run in a circle.");
  expect((who() as HTMLInputElement).value).toBe("mau");
  fireEvent.keyDown(who(), { key: "Escape" });
  await wait();
  expect(screen.queryByRole("combobox", { name: "Who?" })).toBeNull();
  expect(document.activeElement).toBe(button("Add a relationship"));
});

test("removing_asks_nothing_and_shows_undo", async () => {
  await open();
  await click("Edit");
  await click("Remove: ruled by Osric");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(calls("remove_relationship")).toEqual([{ timeline: "canon", id: "r-b" }]);
  expect(names()).toEqual(["Aldric", "Edda"]);
  expect(screen.getByText("Removed: Orrenmark ruled by Osric")).toBeTruthy();
  expect(document.activeElement).not.toBe(document.body);
  await click("Undo");
  await wait(100);
  expect(calls("restore_revision").length).toBe(1);
});

const branch = async () => {
  fireEvent.change(screen.getByRole("combobox", { name: "Timeline" }), { target: { value: "alt" } });
  await wait();
};

test("in_a_branch_a_removed_one_comes_back_and_an_own_version_goes_back", async () => {
  store[0].removed = true;
  instead = (cmd) => (cmd === "inherit_relationship" ? Promise.reject({ kind: "Refused", message: "it starts after this one branches off" }) : undefined);
  await open();
  await branch();
  await click("Edit");
  await click("Bring back: ruled by Aldric");
  expect(calls("inherit_relationship")).toEqual([{ timeline: "alt", id: "r-a" }]);
  expect(within(section()).getByRole("alert").textContent).toBe("it starts after this one branches off");
  instead = (cmd) => (cmd === "inherit_relationship" ? null : undefined);
  await click("Edit: ruled by Osric");
  await click("Back to the parent timeline's version");
  expect(calls("inherit_relationship")[1]).toEqual({ timeline: "alt", id: "r-b" });
});

test("in_canon_there_is_no_parent_to_go_back_to", async () => {
  await open();
  await openLine("Osric");
  expect(screen.queryByRole("button", { name: /parent/ })).toBeNull();
});

const menuOn = async (name: string) => {
  fireEvent.contextMenu(within(section()).getByRole("button", { name }));
  await wait();
  return screen.getByRole("menu");
};
const items = (menu: HTMLElement) => within(menu).getAllByRole("menuitem").map((i) => i.textContent!.trim());

test("a_lines_menu_lists_everything_and_works_while_reading", async () => {
  await open();
  const menu = await menuOn("Osric");
  expect(items(menu)).toEqual([
    "Open Osric", "Edit Osric", "Archive Osric",
    "Edit this relationship…", "Add another “ruled by”…", "Add a relationship…", "Remove this relationship",
    "Edit the kind “reign”", "Choose a picture…",
  ]);
  await act(async () => void fireEvent.click(within(menu).getByRole("menuitem", { name: "Edit this relationship…" })));
  await wait();
  expect(button("Done")).toBeTruthy();
  expect(document.activeElement).toBe(box("From"));
  expect(box("From").value).toBe("year 950");
});

test("add_another_from_the_menu_goes_straight_to_who", async () => {
  await open();
  await act(async () => void fireEvent.click(within(await menuOn("Osric")).getByRole("menuitem", { name: "Add another “ruled by”…" })));
  await wait();
  expect(document.activeElement).toBe(who());
});

test("removing_from_the_menu_needs_no_editing", async () => {
  await open();
  await act(async () => void fireEvent.click(within(await menuOn("Osric")).getByRole("menuitem", { name: "Remove this relationship" })));
  await wait();
  expect(calls("remove_relationship")).toEqual([{ timeline: "canon", id: "r-b" }]);
  expect(screen.queryByRole("button", { name: "Done" })).toBeNull();
});

test("with_none_yet_there_is_a_section_to_add_to_only_while_editing", async () => {
  store = [];
  await open();
  expect(screen.queryByRole("region", { name: "Relationships" })).toBeNull();
  await click("Edit");
  expect(within(section()).getByRole("button", { name: "Add a relationship" })).toBeTruthy();
});
