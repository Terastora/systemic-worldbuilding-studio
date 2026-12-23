import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Related } from "./bindings/Related";
import type { RelationshipType } from "./bindings/RelationshipType";
import { openPages } from "./testing";
import Workspace from "./Workspace";

// Adding, editing and removing relationships (#21), against a small stand-in for the core.
const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 6, created_at: "2026-12-21T00:00:00Z", archived: false };
const land = { id: "land", type_id: "holding", type_name: "Holding", name: "Orrenmark", summary: "", calculated: [], body_md: "A kingdom.", canon_status: "canon", canon_label: "Canon", attributes: "{}", dates_meta: "{}", linked_from: [], links: [], archived: false, own_version: true, aliases: [], tags: [] };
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
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  instead = (cmd) => (cmd === "add_relationship" ? Promise.reject({ kind: "Refused", message: "Not added, because it would run in a circle." }) : undefined);
  await open();
  await add();
  await click("ruled by");
  await name("mau");
  fireEvent.keyDown(who(), { key: "Enter" });
  await wait();
  expect(within(section()).getByRole("alert").textContent).toBe("Not added, because it would run in a circle.");
  expect(scroll.mock.contexts).toContain(within(section()).getByRole("alert"));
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
    "Open Osric", "Edit Osric", "Ties of Osric", "Archive Osric",
    "Edit this relationship…", "Add another “ruled by”…", "Add a relationship…", "Remove this relationship",
    "Edit the kind “reign”", "Choose a picture…", "Choose a background for this entry…",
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

/** A save that waits to be answered. */
const held = () => {
  let done!: (v: unknown) => void, fail!: (e: unknown) => void;
  const promise = new Promise((d, f) => ((done = d), (fail = f)));
  promise.catch(() => {}); // failing it unasked is no error
  return { promise, done, fail };
};
const undoKey = async () => {
  button("Done").focus();
  fireEvent.keyDown(document.activeElement!, { key: "z", ctrlKey: true });
  await wait(50);
};
const blur = async (name: string) => {
  fireEvent.blur(box(name));
  await wait();
};

test.each([
  ["0.05", ["0", ".0", "5"]],
  ["1.05", ["1", ".0", "5"]],
  ["100.01", ["1", "0", "0", ".0", "1"]],
  ["-0.5", ["-0", ".5"]],
])("strength_%s_stays_what_is_typed", async (text, keys) => {
  await open();
  await openLine("Osric");
  for (const key of keys) type("Strength", box("Strength").value + key);
  expect(box("Strength").value).toBe(text);
  await blur("Strength");
  expect(calls("update_relationship").at(-1)!.patch).toEqual({ strength: Number(text) });
});

test("a_refused_part_is_kept_when_what_was_typed_meanwhile_is_saved", async () => {
  const first = held();
  let n = 0;
  instead = (cmd) => (cmd === "update_relationship" && !n++ ? first.promise : undefined);
  await open();
  await openLine("Osric");
  type("Notes", "lost?");
  await blur("Notes");
  type("Source", "Chronicle");
  await act(async () => first.fail({ kind: "Refused", message: "no notes" }));
  await wait(700);
  expect(box("Notes").value).toBe("lost?");
  expect(screen.getByText("Couldn't save: no notes")).toBeTruthy();
  await undoKey();
  expect(calls("restore_revision").length).toBe(0);
  type("State", "secret");
  await blur("State");
  expect(calls("update_relationship").at(-1)!.patch).toEqual({ notes: "lost?", status: "secret" });
  expect(screen.queryByText("Couldn't save: no notes")).toBeNull();
});

test("a_saved_line_does_not_hide_that_the_entry_was_not_saved", async () => {
  instead = (cmd) => (cmd === "update_entry" ? Promise.reject({ kind: "Refused", message: "that name is taken" }) : undefined);
  await open();
  await openLine("Osric");
  fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Other" } });
  fireEvent.blur(screen.getByLabelText("Name"));
  await wait();
  type("Notes", "x");
  await blur("Notes");
  expect(screen.getByText("Couldn't save: that name is taken")).toBeTruthy();
  await undoKey();
  expect(calls("restore_revision").length).toBe(0);
});

test("a_removal_answered_on_another_page_offers_no_undo_there", async () => {
  const slow = held();
  instead = (cmd) => (cmd === "remove_relationship" ? slow.promise : undefined);
  await open();
  await click("Edit");
  await click("Remove: ruled by Osric");
  fireEvent.click(within(openPages()).getByRole("button", { name: "Overview" }));
  await wait();
  await act(async () => slow.done(null));
  await wait();
  expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
});

test("a_tag_saved_after_a_removal_ends_the_offer_to_undo_it", async () => {
  instead = (cmd) => (cmd === "set_tags" ? null : undefined);
  await open();
  await click("Edit");
  await click("Remove: ruled by Osric");
  expect(button("Undo")).toBeTruthy();
  const tag = screen.getByLabelText("Add tag");
  fireEvent.change(tag, { target: { value: "coast" } });
  fireEvent.keyDown(tag, { key: "Enter" });
  await wait();
  expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
});

test.each(["waiting", "on its way"])("a_line_an_undo_takes_away_while_its_save_is_%s_is_let_go", async (when) => {
  const restore = held();
  const save = held();
  instead = (cmd) => (cmd === "restore_revision" ? restore.promise : cmd === "update_relationship" ? save.promise : undefined);
  await open();
  await openLine("Osric");
  await undoKey();
  box("Notes").focus();
  type("Notes", "typed during the undo");
  if (when === "on its way") await blur("Notes");
  store = store.filter((r) => r.id !== "r-b");
  await act(async () => restore.done({ entry: land, problems: [], relationships_changed: true }));
  await wait();
  await act(async () => save.fail({ kind: "Refused", message: "gone" }));
  await wait(700);
  expect(screen.queryByText(/Couldn't save/)).toBeNull();
  expect(screen.queryByText("Saving…")).toBeNull();
  expect(calls("update_relationship").length).toBe(when === "waiting" ? 0 : 1);
  expect(section().contains(document.activeElement)).toBe(true);
});

test("an_undo_during_a_lines_save_still_shows_the_entrys_old_text", async () => {
  const restore = held();
  const save = held();
  let back = false;
  instead = (cmd) =>
    cmd === "restore_revision" ? restore.promise : cmd === "update_relationship" ? save.promise : cmd === "get_entry" && back ? { ...land, summary: "As it was" } : undefined;
  await open();
  await openLine("Osric");
  await undoKey();
  type("Notes", "x");
  await blur("Notes");
  back = true;
  await act(async () => restore.done({ entry: { ...land, summary: "As it was" }, problems: [], relationships_changed: false }));
  await wait();
  expect(screen.getByLabelText<HTMLTextAreaElement>("Summary").value).toBe("As it was");
});

test.each([["Io"], ["Refused"]])("removing_a_line_with_unsaved_words_(%s)_asks_for_a_second_press", async (kind) => {
  instead = (cmd) => (cmd === "update_relationship" ? Promise.reject({ kind, message: "disk full" }) : undefined);
  await open();
  await openLine("Osric");
  type("Notes", "x");
  await blur("Notes");
  await click("Remove");
  expect(calls("remove_relationship").length).toBe(0);
  expect(box("Notes").value).toBe("x");
  expect(section().textContent).toContain("isn't saved yet");
  await click("Remove");
  expect(calls("remove_relationship").length).toBe(1);
  expect(screen.queryByText(/Couldn't save/)).toBeNull();
  expect(screen.queryByText(/retrying|Saving/i)).toBeNull();
});

test("nothing_can_be_typed_into_a_line_while_it_is_removed", async () => {
  const slow = held();
  instead = (cmd) => (cmd === "remove_relationship" ? slow.promise : undefined);
  await open();
  await openLine("Osric");
  await click("Remove");
  expect(within(section()).queryByLabelText("Notes")).toBeNull();
});

test("removing_in_one_timeline_keeps_what_waits_for_another", async () => {
  instead = (cmd, args) => (cmd === "update_relationship" && args.timeline === "canon" ? Promise.reject({ kind: "Io", message: "busy" }) : undefined);
  await open();
  await openLine("Osric");
  type("Notes", "x");
  await blur("Notes");
  await branch();
  await click("Edit");
  await click("Remove: ruled by Osric");
  const before = calls("update_relationship").length;
  await wait(3200);
  expect(calls("update_relationship").length).toBeGreaterThan(before);
}, 10000);

test("a_cancelled_add_that_is_still_on_its_way_opens_nothing", async () => {
  const slow = held();
  instead = (cmd) => (cmd === "add_relationship" ? slow.promise : undefined);
  await open();
  await add();
  await click("ruled by");
  await name("mau");
  fireEvent.keyDown(who(), { key: "Enter" });
  await wait();
  await click("Cancel");
  screen.getByLabelText("Name").focus();
  await act(async () => slow.done(line("maud", "Maud", 0, { id: "r-new" })));
  await wait();
  expect(within(section()).queryByLabelText("Notes")).toBeNull();
  expect(document.activeElement).toBe(screen.getByLabelText("Name"));
});

test("an_entry_made_for_a_refused_add_shows_in_the_sidebar", async () => {
  instead = (cmd) => (cmd === "add_relationship" ? Promise.reject({ kind: "Refused", message: "no" }) : undefined);
  await open();
  await add();
  await click("ruled by");
  await name("Bo");
  const before = calls("list_categories").length;
  fireEvent.keyDown(who(), { key: "ArrowDown" });
  fireEvent.keyDown(who(), { key: "Enter" });
  await wait();
  expect(calls("list_categories").length).toBeGreaterThan(before);
});

const border = kind("border", "borders", "borders", ["holding"], ["holding"], { directed: false });
const withBorders = () => {
  instead = (cmd, args) =>
    cmd === "relationship_types" ? [...kinds, border] : cmd === "find_entries" && (args.types as string[])[0] === "holding" ? [{ id: "vail", name: "Vail", summary: "", type_name: "Holding", aliases: [] }] : undefined;
};

test("matches_for_one_phrase_are_not_taken_for_another", async () => {
  withBorders();
  await open();
  await add();
  await click("borders");
  await name("a");
  fireEvent.click(button("ruled by"));
  fireEvent.keyDown(who(), { key: "Enter" });
  await wait();
  expect(calls("add_relationship")[0]).toMatchObject({ kind: "reign", other: "maud" });
});

test("add_another_of_a_kind_that_is_the_same_both_ways_has_its_phrase_pressed", async () => {
  withBorders();
  store = [line("v", "Vail", 900, { kind: "border", phrase: "borders", inverse: true })];
  await open();
  await act(async () => void fireEvent.click(within(await menuOn("Vail")).getByRole("menuitem", { name: "Add another “borders”…" })));
  await wait();
  expect(button("borders").getAttribute("aria-pressed")).toBe("true");
});

test("after_removing_a_line_above_the_open_one_the_focus_goes_to_another_lines_button", async () => {
  await open();
  await openLine("Osric");
  await click("Remove: ruled by Aldric");
  expect(document.activeElement).toBe(button("Edit: ruled by Edda"));
});

test("a_focus_that_found_no_place_is_forgotten", async () => {
  store = [line("b", "Osric", 950)];
  await open();
  await act(async () => void fireEvent.click(within(await menuOn("Osric")).getByRole("menuitem", { name: "Remove this relationship" })));
  await wait();
  await click("Edit");
  expect(document.activeElement).not.toBe(button("Add a relationship"));
});

test("a_double_click_on_the_bin_removes_one_line", async () => {
  await open();
  await click("Edit");
  fireEvent.click(button("Remove: ruled by Osric"), { detail: 2 });
  await wait();
  expect(calls("remove_relationship").length).toBe(0);
});

test("a_kinds_own_field_called_from_does_not_share_the_dates_ids", async () => {
  instead = (cmd) => (cmd === "relationship_types" ? [{ ...kinds[0], fields: [{ ...seat, key: "from", label: "Sent from" }] }] : undefined);
  store[1].problems = [{ key: "from", message: "Bad date" }, { key: "metadata.from", message: "Bad place" }];
  await open();
  await openLine("Osric");
  const ids = [...section().querySelectorAll("[id]")].map((e) => e.id);
  expect(new Set(ids).size).toBe(ids.length);
});
