import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { DateLook } from "./bindings/DateLook";
import type { Entry } from "./bindings/Entry";
import type { FieldDef } from "./bindings/FieldDef";
import type { UniverseInfo } from "./bindings/UniverseInfo";
import { openPages, typeBody } from "./testing";
import Workspace from "./Workspace";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael: UniverseInfo = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 2, created_at: "2026-12-21T00:00:00Z", archived: false };
const f = (key: string, extra: Partial<FieldDef> = {}): FieldDef => ({
  id: `f-${key}`,
  key,
  label: key[0].toUpperCase() + key.slice(1),
  kind: "text",
  required: false,
  indexed: false,
  min: null,
  max: null,
  pattern: null,
  options: [],
  target_type: null,
  ...extra,
});
const personType = {
  id: "person",
  key: "person",
  name: "Characters",
  parent_type_id: null,
  schema_version: 3,
  fields: [f("title"), f("age", { kind: "number", min: 0 }), f("house", { kind: "reference", target_type: "faction" })],
  inherited: [],
  entry_count: 1,
  child_count: 0,
};
let ilse: Entry;
let saved: Record<string, unknown>[];
beforeEach(() => {
  ilse = {
    id: "ilse",
    type_id: "person",
    type_name: "Characters",
    name: "Ilse Varn",
    summary: "Queen of Saltmarch",
    body_md: "Rose to power.",
    canon_status: "canon",
    canon_label: "Canon",
    attributes: '{"title": "Queen", "house": "varn"}',
    dates_meta: "{}", dates_unread: [],
    linked_from: [],
    archived_links: [], box_caption: "", sources: "", author_notes: "", links: [],
    archived: false,
    own_version: true,
    aliases: [],
    tags: [],
    attachments: [],
    calculated: [],
  };
  saved = [];
  personType.fields = [f("title"), f("age", { kind: "number", min: 0 }), f("house", { kind: "reference", target_type: "faction" })];
  invoke.mockReset();
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => {
    if (cmd === "archive_entry" || cmd === "restore_entry") {
      ilse = { ...ilse, archived: cmd === "archive_entry" };
      return Promise.resolve();
    }
    if (cmd === "update_entry") {
      const patch = args.patch as Record<string, string>;
      saved.push(patch);
      ilse = { ...ilse, ...Object.fromEntries(Object.entries(patch).filter(([, v]) => v != null)) };
      const dates = asRead(JSON.parse(ilse.dates_meta));
      ilse.dates_unread = Object.keys(dates).filter((end) => !dates[end].lo);
      ilse.dates_meta = JSON.stringify(dates);
      const values = JSON.parse(ilse.attributes);
      if (values.born?.from || values.born?.to) values.born = asRead(values.born);
      ilse.attributes = JSON.stringify(values);
      const problems = patch.attributes?.includes("-1") ? [{ key: "age", message: "Age must be at least 0" }] : [];
      return Promise.resolve({ entry: ilse, problems });
    }
    const answers: Record<string, unknown> = {
      list_timelines: [
        { id: "canon", name: "Canon", parent_id: null },
        { id: "alt", name: "Ilse never rules", parent_id: "canon" },
      ],
      list_categories: [{ type_id: "person", key: "person", name: "Characters", count: 1 }],
      list_entries: [{ id: "ilse", name: ilse.name, summary: "", aliases: [] }],
      get_entry:
        args?.id === "new1" ? { ...ilse, id: "new1", name: "Untitled entry", attributes: "{}" } : args?.timeline === "alt" ? { ...ilse, own_version: false } : ilse,
      get_type: { ...personType },
      list_link_targets: [
        { id: "varn", name: "House Varn", summary: "", aliases: [] },
        { id: "holt", name: "House Holt", summary: "", aliases: [] },
      ],
      look_at_date: lookAt(String(args?.text)),
      list_archived: [],
      create_entry: { ...ilse, id: "new1", name: "Untitled entry", attributes: "{}" },
      delete_entry: { deleted: false, referrers: [{ id: "oren", name: "Oren the Elder", via: "field house" }] },
    };
    return Promise.resolve(answers[cmd]);
  });
});
afterEach(cleanup);

const lookAt = (text: string): DateLook =>
  text === "year 961" && ilse.dates_meta.includes("961") && !ilse.dates_meta.includes('"lo"')
    ? { line: "Counts as year 961 day 1, as before", read: true, offers: [], anew: "Count the whole year", lasted: null }
    : /^year \d+$/.test(text) ? { line: `Some time in ${text}`, read: true, offers: [], anew: null, lasted: null }
      : { line: `“${text}” isn't understood.`, read: false, offers: [], anew: null, lasted: null };
/** The core says how it read each end of a date: here "year N" and nothing else. */
const asRead = (dates: Record<string, { entered: string; lo?: number }>) =>
  Object.fromEntries(Object.entries(dates).map(([end, { entered }]) => [end, { calendar: "plain", entered, ...(/^year \d+$/.test(entered) && { lo: 1, hi: 2 }) }]));
const sidebar = () => screen.getByRole("navigation", { name: "Encyclopedia" });
const details = () => screen.getByRole("complementary", { name: "Details" });
async function openIlse() {
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.click(await within(sidebar()).findByRole("button", { name: /^Characters/ }));
  fireEvent.click(await within(sidebar()).findByRole("button", { name: "Ilse Varn" }));
  await screen.findByRole("heading", { name: "Ilse Varn" });
}
async function edit() {
  await openIlse();
  fireEvent.click(screen.getByRole("button", { name: "Edit" }));
}
const lastPatch = () => saved[saved.length - 1];

test("the_infobox_shows_field_labels_and_links_open_their_entry", async () => {
  await openIlse();
  expect(await within(details()).findByText("Title")).toBeTruthy();
  fireEvent.click(await within(details()).findByRole("button", { name: "House Varn" }));
  expect(within(openPages()).getByRole("button", { name: "House Varn", current: "page" })).toBeTruthy();
});

test("editing_in_place_autosaves_after_typing_stops", async () => {
  await edit();
  const name = screen.getByLabelText("Name");
  fireEvent.change(name, { target: { value: "Ilse the Bold" } });
  fireEvent.blur(name);
  await vi.waitFor(() => expect(lastPatch()).toEqual({ name: "Ilse the Bold" }), { timeout: 200 });
  typeBody("Rose to power after the flood.");
  expect(saved.length).toBe(1);
  await vi.waitFor(() => expect(lastPatch()).toEqual({ body_md: "Rose to power after the flood." }), { timeout: 2000 });
  expect(await screen.findByText("Saved")).toBeTruthy();
  expect(within(openPages()).getByRole("button", { name: "Ilse the Bold" })).toBeTruthy();
});

test("done_saves_at_once_and_leaves_edit_mode", async () => {
  await edit();
  fireEvent.change(screen.getByLabelText("Summary"), { target: { value: "Exiled queen" } });
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  await vi.waitFor(() => expect(lastPatch()).toEqual({ summary: "Exiled queen" }), { timeout: 300 });
  expect(screen.queryByLabelText("Summary")).toBeNull();
});

test("field_controls_save_typed_values_and_show_problems", async () => {
  await edit();
  fireEvent.change(await within(details()).findByLabelText("Age"), { target: { value: "-1" } });
  await vi.waitFor(() => expect(JSON.parse(lastPatch().attributes as string)).toEqual({ title: "Queen", house: "varn", age: -1 }), { timeout: 2000 });
  expect(await within(details()).findByText("Age must be at least 0")).toBeTruthy();
  fireEvent.change(within(details()).getByLabelText("House"), { target: { value: "holt" } });
  await vi.waitFor(() => expect(JSON.parse(lastPatch().attributes as string).house).toBe("holt"), { timeout: 2000 });
});

test("dates_take_year_and_day_and_flag_what_they_cannot_read", async () => {
  await edit();
  fireEvent.change(await within(details()).findByLabelText("From"), { target: { value: "year 389" } });
  await vi.waitFor(() => expect(JSON.parse(lastPatch().dates_meta as string)).toEqual({ from: { entered: "year 389" } }), { timeout: 2000 });
  // The core's answer has to be there first.
  await screen.findByText("Saved");
  fireEvent.change(within(details()).getByLabelText("To"), { target: { value: "sometime" } });
  // Kept as typed, never thrown away; the core says that it couldn't read it.
  await vi.waitFor(() => expect(JSON.parse(lastPatch().dates_meta as string).to).toEqual({ entered: "sometime" }), { timeout: 2000 });
  // The date that wasn't touched goes back as the core sent it, calendar and all.
  expect(JSON.parse(lastPatch().dates_meta as string).from).toEqual({ calendar: "plain", entered: "year 389", lo: 1, hi: 2 });
  expect(await within(details()).findByText("Not understood")).toBeTruthy();
  fireEvent.change(within(details()).getByLabelText("To"), { target: { value: "year 4" } });
  await waitFor(() => expect(within(details()).queryByText("Not understood")).toBeNull());
});

test("aliases_and_tags_are_added_as_chips", async () => {
  await edit();
  const alias = await within(details()).findByLabelText("Add alias");
  fireEvent.change(alias, { target: { value: "The Salt Queen" } });
  fireEvent.keyDown(alias, { key: "Enter" });
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("set_aliases", { id: "ilse", aliases: ["The Salt Queen"] }));
  const tag = within(details()).getByLabelText("Add tag");
  fireEvent.change(tag, { target: { value: "royalty" } });
  fireEvent.keyDown(tag, { key: "Enter" });
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("set_tags", { id: "ilse", tags: ["royalty"] }));
});

test("an_alternate_timeline_says_edits_apply_only_there", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.change(await screen.findByLabelText("Timeline"), { target: { value: "alt" } });
  fireEvent.click(await within(sidebar()).findByRole("button", { name: /^Characters/ }));
  fireEvent.click(await within(sidebar()).findByRole("button", { name: "Ilse Varn" }));
  fireEvent.click(await screen.findByRole("button", { name: "Edit" }));
  expect(screen.getByText(/Changes here apply only to Ilse never rules/)).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Ilse the Exile" } });
  fireEvent.blur(screen.getByLabelText("Name"));
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("update_entry", { timeline: "alt", id: "ilse", patch: { name: "Ilse the Exile" } }), { timeout: 2000 });
});

test("new_entry_creates_one_and_opens_it_for_editing", async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.click(await screen.findByRole("button", { name: "1 Characters" }));
  fireEvent.click(await screen.findByRole("button", { name: "New entry" }));
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("create_entry", { typeId: "person", timeline: "canon", name: "Untitled entry" }));
  expect(await within(openPages()).findByRole("button", { name: "Untitled entry", current: "page" })).toBeTruthy();
  expect(await screen.findByLabelText("Name")).toBeTruthy();
});

test("archive_then_restore", async () => {
  await openIlse();
  fireEvent.click(screen.getByRole("button", { name: "Archive" }));
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("archive_entry", { id: "ilse" }));
  expect(await screen.findByText(/This entry is archived/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Restore" }));
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("restore_entry", { id: "ilse" }));
});

test("a_permanent_delete_is_confirmed_and_refused_while_linked", async () => {
  ilse = { ...ilse, archived: true };
  await openIlse();
  fireEvent.click(screen.getByRole("button", { name: "Delete permanently" }));
  const dialog = screen.getByRole("dialog", { name: "Delete Ilse Varn permanently?" });
  fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("delete_entry", { id: "ilse" }));
  expect(await within(dialog).findByText("Oren the Elder")).toBeTruthy();
  expect(within(dialog).getByText(/field house/)).toBeTruthy();
});

test("a_deleted_entry_closes_its_tab", async () => {
  ilse = { ...ilse, archived: true };
  const base = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: unknown) => (cmd === "delete_entry" ? Promise.resolve({ deleted: true, referrers: [] }) : base(cmd, args)));
  await openIlse();
  fireEvent.click(screen.getByRole("button", { name: "Delete permanently" }));
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Delete" }));
  await vi.waitFor(() => expect(within(openPages()).queryByRole("button", { name: "Ilse Varn" })).toBeNull());
});

test("the_category_page_lists_archived_entries", async () => {
  const base = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: unknown) =>
    cmd === "list_archived" ? Promise.resolve([{ id: "gone", name: "Old Captain", summary: "", aliases: [] }]) : base(cmd, args),
  );
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.click(await screen.findByRole("button", { name: "1 Characters" }));
  fireEvent.click(await screen.findByRole("button", { name: "Archived (1)" }));
  expect(screen.getByRole("button", { name: /^Old Captain/ })).toBeTruthy();
});

/** update_entry answers from a queue of outcomes, recording how many saves were in flight at once. */
function scriptedSaves(outcomes: ("ok" | "transient" | "notfound")[]) {
  const base = invoke.getMockImplementation()!;
  const stats = { inFlight: 0, most: 0, bodies: [] as string[] };
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => {
    if (cmd !== "update_entry") return base(cmd, args);
    const outcome = outcomes.shift() ?? "ok";
    stats.inFlight++;
    stats.most = Math.max(stats.most, stats.inFlight);
    stats.bodies.push((args.patch as { body_md?: string }).body_md ?? "");
    return new Promise((resolve, reject) =>
      setTimeout(() => {
        stats.inFlight--;
        if (outcome === "ok") resolve(base(cmd, args));
        else reject(outcome === "transient" ? { kind: "Db", message: "disk busy" } : { kind: "NotFound", message: "entry ilse was not found" });
      }, 150),
    );
  });
  return stats;
}

test("a_failed_save_never_overwrites_a_newer_edit", async () => {
  const stats = scriptedSaves(["transient", "ok"]);
  await edit();
  typeBody("abc");
  await vi.waitFor(() => expect(stats.bodies).toEqual(["abc"]), { timeout: 2000 });
  // Typed while the first save is still in flight; Done asks for an immediate save.
  typeBody("abcd");
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  await vi.waitFor(() => expect(stats.bodies).toEqual(["abc", "abcd"]), { timeout: 2000 });
  await new Promise((r) => setTimeout(r, 400));
  expect(stats.bodies).toEqual(["abc", "abcd"]);
  expect(stats.most).toBe(1);
});

test("a_save_that_cannot_succeed_says_why_and_stops_retrying", async () => {
  const stats = scriptedSaves(["notfound", "notfound"]);
  await edit();
  typeBody("abc");
  expect(await screen.findByText(/Couldn't save: entry ilse was not found/, {}, { timeout: 2000 })).toBeTruthy();
  await new Promise((r) => setTimeout(r, 600));
  expect(stats.bodies).toEqual(["abc"]);
});

/** Refuses for good every save with one of these parts, and says which patches arrived. */
function refusing(...bad: string[]) {
  const base = invoke.getMockImplementation()!;
  const sent: Record<string, string>[] = [];
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => {
    if (cmd !== "update_entry") return base(cmd, args);
    const patch = args.patch as Record<string, string>;
    sent.push(patch);
    return Object.keys(patch).some((k) => bad.includes(k)) ? Promise.reject({ kind: "Invalid", message: "Not that" }) : base(cmd, args);
  });
  return { sent, bad };
}
const put = async (label: string, value: string) => {
  const box = screen.getByRole("textbox", { name: label });
  fireEvent.change(box, { target: { value } });
  await act(async () => void fireEvent.blur(box));
  await act(async () => void (await new Promise((r) => setTimeout(r, 30))));
};
const valueOf = (label: string) => (screen.getByRole("textbox", { name: label }) as HTMLInputElement).value;
const refusal = () => screen.queryByText(/Couldn't save: Not that/);

test("refused_words_stay_with_their_message_until_they_are_stored", async () => {
  await edit();
  const { sent, bad } = refusing("author_notes");
  await put("Author's notes", "He did it");
  expect(refusal()).toBeTruthy();
  // Another box is saved, and the refused words are tried again, apart.
  await put("Summary", "Queen");
  expect(sent).toEqual([{ author_notes: "He did it" }, { summary: "Queen" }, { author_notes: "He did it" }]);
  expect(refusal()).toBeTruthy();
  expect([valueOf("Author's notes"), valueOf("Summary")]).toEqual(["He did it", "Queen"]);
  // What is typed there since goes instead.
  await put("Author's notes", "She did it");
  expect(valueOf("Author's notes")).toBe("She did it");
  bad.length = 0;
  await put("Summary", "Queen of Vael");
  expect(sent.slice(-2)).toEqual([{ summary: "Queen of Vael" }, { author_notes: "She did it" }]);
  expect(refusal()).toBeNull();
  await put("Summary", "Queen");
  expect(sent.at(-1)).toEqual({ summary: "Queen" });
});

test("one_refused_part_never_holds_back_what_was_typed_with_it", async () => {
  await edit();
  const { sent } = refusing("sources", "body_md");
  fireEvent.change(screen.getByRole("textbox", { name: "Sources" }), { target: { value: "A roll" } });
  fireEvent.change(screen.getByRole("textbox", { name: "Author's notes" }), { target: { value: "Hush" } });
  typeBody("Lost?");
  await put("Summary", "Queen");
  const stored = sent.filter((p) => !p.sources && !p.body_md);
  expect(stored).toEqual(expect.arrayContaining([{ author_notes: "Hush" }, { summary: "Queen" }]));
  expect(refusal()).toBeTruthy();
  // Nor does a stored part put the page back to what is stored.
  await put("Summary", "Queen of Vael");
  expect(valueOf("Sources")).toBe("A roll");
  expect(screen.getByLabelText("Body").textContent).toBe("Lost?");
});

test("what_was_typed_while_a_refusal_was_on_its_way_wins", async () => {
  await edit();
  const base = invoke.getMockImplementation()!;
  const sent: Record<string, string>[] = [];
  let answer = () => {};
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => {
    if (cmd !== "update_entry") return base(cmd, args);
    sent.push(args.patch as Record<string, string>);
    if (sent.length > 1) return base(cmd, args);
    return new Promise((_, reject) => (answer = () => reject({ kind: "Invalid", message: "Not that" })));
  });
  fireEvent.change(screen.getByRole("textbox", { name: "Sources" }), { target: { value: "Old" } });
  await put("Author's notes", "Old");
  // The first save is still on its way.
  fireEvent.change(screen.getByRole("textbox", { name: "Author's notes" }), { target: { value: "" } });
  await act(async () => answer());
  await put("Summary", "Queen");
  await act(async () => void (await new Promise((r) => setTimeout(r, 600))));
  expect([ilse.sources, ilse.author_notes, ilse.summary]).toEqual(["Old", "", "Queen"]);
  expect(valueOf("Author's notes")).toBe("");
  expect(refusal()).toBeNull();
});

test("an_older_value_that_was_put_back_never_lands_after_a_newer_one", async () => {
  await edit();
  const base = invoke.getMockImplementation()!;
  const answers = ["refused", "busy", "busy"];
  const sent: Record<string, string>[] = [];
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => {
    if (cmd !== "update_entry") return base(cmd, args);
    sent.push(args.patch as Record<string, string>);
    const answer = answers.shift() ?? "ok";
    if (answer === "ok") return base(cmd, args);
    return Promise.reject(answer === "busy" ? { kind: "Db", message: "disk busy" } : { kind: "Invalid", message: "Not that" });
  });
  const type = (label: string, value: string) => fireEvent.change(screen.getByRole("textbox", { name: label }), { target: { value } });
  type("Sources", "A roll");
  // Both are refused together; then the sources alone meet a busy disk, and the queue rests.
  await put("Author's notes", "OLD");
  expect(sent).toEqual([{ sources: "A roll", author_notes: "OLD" }, { sources: "A roll" }]);
  // So do the notes alone, which go behind the summary.
  await put("Summary", "Queen");
  expect(sent.slice(2)).toEqual([{ author_notes: "OLD" }]);
  await put("Author's notes", "NEW");
  expect([ilse.author_notes, ilse.sources, ilse.summary]).toEqual(["NEW", "A roll", "Queen"]);
  expect(valueOf("Author's notes")).toBe("NEW");
});

test("a_refused_field_of_the_type_stays_in_its_box", async () => {
  await edit();
  const { bad } = refusing("attributes");
  await put("Title", "Regent");
  await put("Summary", "Queen");
  expect(valueOf("Title")).toBe("Regent");
  expect(refusal()).toBeTruthy();
  bad.length = 0;
  await put("Summary", "Queen of Vael");
  expect(refusal()).toBeNull();
  expect(JSON.parse(ilse.attributes as string).title).toBe("Regent");
});

test("a_busy_disk_with_refused_words_is_not_asked_without_a_pause", async () => {
  await edit();
  const { sent } = refusing("author_notes");
  await put("Author's notes", "He did it");
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => {
    if (cmd !== "update_entry") return Promise.resolve(undefined);
    sent.push(args.patch as Record<string, string>);
    return Promise.reject({ kind: "Db", message: "disk busy" });
  });
  await put("Summary", "Queen");
  await new Promise((r) => setTimeout(r, 200));
  expect(sent.length).toBeLessThan(5);
});

test("closing_the_universe_saves_the_waiting_edit_first", async () => {
  const order: string[] = [];
  const base = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => {
    if (cmd === "update_entry") order.push("save");
    return base(cmd, args);
  });
  const onClose = vi.fn(() => order.push("close"));
  render(<Workspace universe={vael} onClose={onClose} />);
  fireEvent.click(await within(sidebar()).findByRole("button", { name: /^Characters/ }));
  fireEvent.click(await within(sidebar()).findByRole("button", { name: "Ilse Varn" }));
  fireEvent.click(await screen.findByRole("button", { name: "Edit" }));
  typeBody("last words");
  fireEvent.click(screen.getByRole("button", { name: "Close universe" }));
  await vi.waitFor(() => expect(onClose).toHaveBeenCalled());
  expect(order).toEqual(["save", "close"]);
});

test("leaving_a_field_saves_at_once", async () => {
  await edit();
  const summary = screen.getByLabelText("Summary");
  fireEvent.change(summary, { target: { value: "Exiled" } });
  fireEvent.blur(summary);
  await vi.waitFor(() => expect(lastPatch()).toEqual({ summary: "Exiled" }), { timeout: 200 });
});

test("editing_after_a_type_change_shows_the_new_fields", async () => {
  await openIlse();
  await within(details()).findByText("Title");
  personType.fields = [f("family")];
  fireEvent.click(screen.getByRole("button", { name: "Edit" }));
  expect(await within(details()).findByLabelText("Family")).toBeTruthy();
  expect(within(details()).queryByLabelText("Title")).toBeNull();
});

test("a_name_is_saved_once_when_its_box_is_left_not_while_typing", async () => {
  await edit();
  const name = screen.getByLabelText("Name");
  typeBody("abc");
  for (const value of ["Ilse", "Ilse V", "Ilse Voss"]) fireEvent.change(name, { target: { value } });
  // The body's own save goes out meanwhile, without the half-typed name.
  await vi.waitFor(() => expect(saved).toEqual([{ body_md: "abc" }]), { timeout: 2000 });
  expect((name as HTMLInputElement).value).toBe("Ilse Voss");
  fireEvent.blur(name);
  await vi.waitFor(() => expect(saved).toEqual([{ body_md: "abc" }, { name: "Ilse Voss" }]), { timeout: 300 });
});

test("closing_while_the_cursor_is_in_the_name_box_saves_the_name", async () => {
  await edit();
  fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Ilse Voss" } });
  fireEvent.click(screen.getByRole("button", { name: "Close universe" }));
  await vi.waitFor(() => expect(saved).toEqual([{ name: "Ilse Voss" }]), { timeout: 300 });
});

test("undo_while_editing_puts_the_date_box_back_too", async () => {
  const plain = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => {
    if (cmd === "entry_history") return Promise.resolve([2, 1].map((seq) => ({ seq, changed_at: "2026-01-01T00:00:00Z", changes: ["Dates"] })));
    if (cmd === "restore_revision") return Promise.resolve({ entry: (ilse = { ...ilse, dates_meta: '{"from":{"entered":"year 389"}}' }), problems: [] });
    return plain(cmd, args);
  });
  await edit();
  const from = (await within(details()).findByLabelText("From")) as HTMLInputElement;
  fireEvent.change(from, { target: { value: "year 500 " } });
  expect(from.value).toBe("year 500 ");
  fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
  await screen.findByText("Undone: Dates");
  await waitFor(() => expect(from.value).toBe("year 389"));
});

test.each(["Db", "Validation"])("undo_keeps_away_from_text_a_failed_save_left_on_the_page_%s", async (kind) => {
  await edit();
  const plain = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => (cmd === "update_entry" ? Promise.reject({ kind, message: "no" }) : plain(cmd, args)));
  fireEvent.change(await within(details()).findByLabelText("From"), { target: { value: "year 500" } });
  fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
  await screen.findByText(/isn't saved, so undo would lose it/);
  expect(invoke.mock.calls.some((c) => c[0] === "restore_revision")).toBe(false);
});

test("undo_leaves_an_inherited_entry_alone", async () => {
  ilse = { ...ilse, own_version: false };
  const plain = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => (cmd === "entry_history" ? Promise.resolve([2, 1].map((seq) => ({ seq, changed_at: "2026-01-01T00:00:00Z", changes: ["Name"] }))) : plain(cmd, args)));
  await openIlse();
  fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
  await screen.findByText(/the timeline it comes from/);
  expect(invoke.mock.calls.some((c) => c[0] === "restore_revision")).toBe(false);
});

test("a_year_from_before_can_be_counted_whole_and_keeps_its_words", async () => {
  ilse.dates_meta = '{"from":{"calendar":"plain","entered":"year 961"}}';
  await edit();
  const from = await within(details()).findByLabelText<HTMLInputElement>("From");
  act(() => from.focus());
  fireEvent.click(await within(details()).findByRole("button", { name: "Count the whole year" }));
  await waitFor(() => expect(JSON.parse(lastPatch().dates_meta as string)).toEqual({ from: { calendar: "plain", entered: "year 961", anew: true } }), { timeout: 2000 });
  // Asked again after the save.
  expect(await within(details()).findByText("Some time in year 961", { selector: "p" })).toBeTruthy();
  expect(from.value).toBe("year 961");
});

test("undo_of_counting_the_whole_year_says_again_how_the_date_counts", async () => {
  const before = '{"from":{"calendar":"plain","entered":"year 961"}}';
  ilse.dates_meta = before;
  const plain = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => {
    if (cmd === "entry_history") return Promise.resolve([2, 1].map((seq) => ({ seq, changed_at: "2026-01-01T00:00:00Z", changes: ["Dates"] })));
    if (cmd === "restore_revision") return Promise.resolve({ entry: (ilse = { ...ilse, dates_meta: before }), problems: [] });
    return plain(cmd, args);
  });
  await edit();
  const from = await within(details()).findByLabelText<HTMLInputElement>("From");
  act(() => from.focus());
  fireEvent.click(await within(details()).findByRole("button", { name: "Count the whole year" }));
  await within(details()).findByText("Some time in year 961", { selector: "p" });
  // Leaving the box asks once more by itself.
  await act(async () => (from.blur(), void (await new Promise((r) => setTimeout(r, 50)))));
  fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
  await screen.findByText("Undone: Dates");
  expect(await within(details()).findByText("Counts as year 961 day 1, as before", { selector: "p" })).toBeTruthy();
});

const born = (value: unknown) => {
  personType.fields = [f("born", { kind: "date" })];
  ilse.attributes = JSON.stringify(value === undefined ? {} : { born: value });
};
const bornSaved = () => JSON.parse(lastPatch().attributes as string);
const dateBox = (name: string) => within(details()).findByLabelText<HTMLInputElement>(name);

test("a_date_field_has_a_start_and_an_end_and_emptying_both_removes_it", async () => {
  born(undefined);
  await edit();
  const [from, to] = [await dateBox("Born From"), await dateBox("Born To")];
  expect(within(details()).getByRole("group", { name: "Born" }).contains(from)).toBe(true);
  fireEvent.change(from, { target: { value: "year 961" } });
  await vi.waitFor(() => expect(bornSaved()).toEqual({ born: { from: { entered: "year 961" } } }), { timeout: 2000 });
  fireEvent.change(to, { target: { value: "sometime" } });
  await waitFor(() => expect(to.getAttribute("aria-invalid")).toBe("true"), { timeout: 2000 });
  expect(document.getElementById(to.getAttribute("aria-describedby")!)!.textContent).toBe("“sometime” isn't understood. Your words are kept.");
  expect(from.getAttribute("aria-invalid")).toBeNull();
  await vi.waitFor(() => expect(bornSaved().born.to).toEqual({ entered: "sometime" }), { timeout: 2000 });
  fireEvent.change(from, { target: { value: "" } });
  fireEvent.change(to, { target: { value: "" } });
  await vi.waitFor(() => expect(bornSaved()).toEqual({}), { timeout: 2000 });
});

test("what_the_core_says_about_a_date_field_is_tied_to_both_boxes", async () => {
  born(undefined);
  const plain = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: unknown) =>
    cmd === "update_entry" ? Promise.resolve({ entry: ilse, problems: [{ key: "born", message: "Born: the start is after the end" }] }) : plain(cmd, args),
  );
  await edit();
  fireEvent.change(await dateBox("Born From"), { target: { value: "year 5" } });
  await within(details()).findByText("Born: the start is after the end", {}, { timeout: 2000 });
  for (const name of ["Born From", "Born To"]) {
    const box = await dateBox(name);
    expect(box.getAttribute("aria-invalid")).toBe("true");
    expect(box.getAttribute("aria-describedby")!.split(" ").map((id) => document.getElementById(id)!.textContent)).toContain("Born: the start is after the end");
  }
});

test("an_unread_date_field_is_spoken_of_only_at_its_box_also_while_typing", async () => {
  born(undefined);
  const plain = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: unknown) => {
    const answer = await plain(cmd, args);
    return cmd === "update_entry" ? { ...answer, problems: [{ key: "born", message: "Born: a date needs a readable year" }] } : answer;
  });
  await edit();
  const from = await dateBox("Born From");
  fireEvent.change(from, { target: { value: "some" } });
  await waitFor(() => expect(JSON.parse(ilse.attributes).born?.from.calendar).toBe("plain"), { timeout: 2000 });
  await act(async () => void (await new Promise((r) => setTimeout(r, 50))));
  expect(within(details()).queryByText(/readable year/)).toBeNull();
  fireEvent.change(from, { target: { value: "somet" } });
  expect(within(details()).queryByText(/readable year/)).toBeNull();
});

test("a_date_field_kept_as_text_shows_as_the_start_and_becomes_a_date", async () => {
  born("year 1040");
  await edit();
  expect((await dateBox("Born From")).value).toBe("year 1040");
  fireEvent.change(await dateBox("Born To"), { target: { value: "year 1041" } });
  await vi.waitFor(
    () => expect(bornSaved()).toEqual({ born: { from: { entered: "year 1040" }, to: { entered: "year 1041" } } }),
    { timeout: 2000 },
  );
});

test("undo_while_editing_puts_a_date_fields_box_back_too", async () => {
  born(undefined);
  const plain = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => {
    if (cmd === "entry_history") return Promise.resolve([2, 1].map((seq) => ({ seq, changed_at: "2026-01-01T00:00:00Z", changes: ["Born"] })));
    if (cmd === "restore_revision") return Promise.resolve({ entry: (ilse = { ...ilse, attributes: '{"born":{"from":{"entered":"year 389"}}}' }), problems: [] });
    return plain(cmd, args);
  });
  await edit();
  const from = await dateBox("Born From");
  fireEvent.change(from, { target: { value: "year 500 " } });
  expect(from.value).toBe("year 500 ");
  fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
  await screen.findByText("Undone: Born");
  await waitFor(() => expect(from.value).toBe("year 389"));
});

test.each([
  [{ from: { entered: "year 961" } }, "year 961"],
  [{ to: { entered: "year 970" } }, "until year 970"],
  [{ from: null, to: null }, "—"],
  [{ from: { entered: "year 961" }, to: { entered: "year 970" } }, "year 961 – year 970"],
  [{ from: { lo: 5, hi: 6 } }, "—"],
  [{}, "—"],
  ["year 1040", "year 1040"],
])("a_date_field_reads_as_words_%j", async (value, words) => {
  born(value);
  await openIlse();
  expect((await within(details()).findByText("Born")).nextElementSibling!.textContent).toBe(words);
});

test("an_entry_without_a_name_shows_a_stand_in_that_is_never_saved", async () => {
  personType.fields = [f("house", { kind: "reference" }), f("friends", { kind: "reference_list" })];
  const nameless = { id: "varn", name: "", summary: "", aliases: [] };
  ilse = { ...ilse, name: "", attributes: '{"house":"varn","friends":["varn"]}', linked_from: [nameless] };
  const plain = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: unknown) => (["list_link_targets", "list_archived"].includes(cmd) ? Promise.resolve([nameless]) : plain(cmd, args)));
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.click(await screen.findByRole("button", { name: "1 Characters" }));
  await screen.findByRole("button", { name: /^\(no name\)\s*No summary yet/ });
  fireEvent.click(screen.getByRole("button", { name: "Archived (1)" }));
  expect(screen.getByRole("button", { name: "Restore (no name)" })).toBeTruthy();
  fireEvent.click(await within(sidebar()).findByRole("button", { name: "(no name)" }));
  await screen.findByRole("heading", { name: "(no name)" });
  expect(within(openPages()).getByRole("button", { name: "(no name)", current: "page" })).toBeTruthy();
  expect(within(openPages()).getByRole("button", { name: "Close (no name)" })).toBeTruthy();
  expect(screen.getByRole("region", { name: "(no name)" })).toBeTruthy();
  // The link field, the list of links and Linked from.
  await vi.waitFor(() => expect(within(details()).getAllByRole("button", { name: "(no name)" })).toHaveLength(3));
  fireEvent.contextMenu(within(sidebar()).getByRole("button", { name: "(no name)" }));
  expect(screen.getByRole("menu", { name: "(no name)" })).toBeTruthy();

  fireEvent.click(screen.getByRole("button", { name: "Edit" }));
  const name = screen.getByLabelText<HTMLInputElement>("Name");
  expect(name.value).toBe("");
  expect(await within(details()).findByRole("option", { name: "(no name)" })).toBeTruthy();
  expect(within(details()).getByRole("button", { name: "Remove (no name)" })).toBeTruthy();
  fireEvent.blur(name);
  fireEvent.change(screen.getByLabelText("Summary"), { target: { value: "Someone" } });
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  await vi.waitFor(() => expect(saved).toEqual([{ summary: "Someone" }]));
  expect(JSON.stringify(invoke.mock.calls)).not.toContain("(no name)");
});

test("a_calculated_field_shows_its_result_and_has_no_box", async () => {
  const c = (key: string, more: object) => ({ key, shown: "", needs: [], about: false, how: "", ...more });
  personType.fields = ["age", "reign", "share"].map((key) => f(key, { kind: "calculated", calculation: { expression: "1.0" } }));
  const results = [c("age", { shown: "about 46", about: true, how: "Only the year" }), c("reign", { needs: ["From", "To"] }), c("share", { how: "It was divided by 0." })];
  ilse = { ...ilse, attributes: "{}", calculated: results };
  await openIlse();
  expect(await within(details()).findByText("about 46")).toBeTruthy();
  expect(within(details()).getByText("It was divided by 0.")).toBeTruthy();
  expect(within(details()).queryByText("Reign")).toBeNull();

  fireEvent.click(screen.getByRole("button", { name: "Edit" }));
  expect(await within(details()).findByText("Appears once From, To are filled in")).toBeTruthy();
  expect(within(details()).queryByRole("textbox", { name: "Age" })).toBeNull();
  // Each save brings the new results, and none of them is sent back.
  const answer = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => {
    if (cmd === "update_entry") ilse = { ...ilse, calculated: [c("age", { shown: "47" }), ...results.slice(1)] };
    return answer(cmd, args);
  });
  fireEvent.change(screen.getByLabelText("Summary"), { target: { value: "Exiled queen" } });
  expect(await within(details()).findByText("47", undefined, { timeout: 2000 })).toBeTruthy();
  expect(lastPatch()).toEqual({ summary: "Exiled queen" });
});

test("a_result_explains_itself_and_leads_to_its_calculation", async () => {
  personType.fields = [f("age", { kind: "calculated", calculation: { expression: "1.0" } })];
  ilse = { ...ilse, attributes: "{}", calculated: [{ key: "age", shown: "about 46", needs: [], about: true, how: "Only the year" }] };
  const answer = invoke.getMockImplementation()!;
  const explained = { type_id: "person", type_name: "Characters", field_id: "f-age", reads: [{ text: "Whole years from ", name: false }, { text: "From", name: true }], inputs: [{ label: "From", shown: "year 924" }, { label: "To", shown: "" }], note: "It is 45 or 46.", span: false };
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => (cmd === "explain_calculation" ? Promise.resolve(explained) : answer(cmd, args)));
  await openIlse();
  const how = await within(details()).findByRole("button", { name: "How Age is worked out" });
  fireEvent.click(how);
  const why = await screen.findByRole("dialog", { name: "How Age is worked out" });
  expect(document.activeElement).toBe(why);
  await within(why).findByText("It is 45 or 46.");
  expect(document.getElementById(why.getAttribute("aria-describedby")!)!.textContent).toBe("Whole years from FromFromyear 924Tonot filled inIt is 45 or 46.");
  fireEvent.keyDown(why, { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(document.activeElement).toBe(how);

  // The right-click menu has it too, with what an entry's page offers.
  fireEvent.contextMenu(how);
  const items = screen.getAllByRole("menuitem").map((i) => i.textContent!.trim());
  expect(items.slice(0, 3)).toEqual(["How it is worked out", "Copy the result", "Change this calculation"]);
  expect(items.some((i) => i.startsWith("History"))).toBe(true);
  fireEvent.click(screen.getByRole("menuitem", { name: "Change this calculation" }));
  expect(((await screen.findByLabelText("Label")) as HTMLInputElement).value).toBe("Age");
});

test("an_explanation_that_comes_late_or_after_an_error_is_the_right_one", async () => {
  personType.fields = [f("age", { kind: "calculated", calculation: { expression: "1.0" } })];
  const result = (shown: string) => [{ key: "age", shown, needs: [], about: false, how: "" }];
  ilse = { ...ilse, attributes: "{}", calculated: result("46") };
  const answer = invoke.getMockImplementation()!;
  const asked: { say: (note: string) => void; fail: () => void }[] = [];
  invoke.mockImplementation((cmd: string, args: Record<string, unknown>) => {
    if (cmd === "update_entry") ilse = { ...ilse, calculated: result(String(47 + asked.length)) };
    if (cmd !== "explain_calculation") return answer(cmd, args);
    return new Promise((done, no) => asked.push({ say: (note) => done({ type_id: "person", type_name: "Characters", field_id: "f-age", reads: [], inputs: [], note, span: false }), fail: () => no({ kind: "Db", message: "The disk is busy" }) }));
  });
  await openIlse();
  fireEvent.click(screen.getByRole("button", { name: "Edit" }));
  fireEvent.click(await within(details()).findByRole("button", { name: "How Age is worked out" }));
  const change = async (value: string) => {
    const n = asked.length;
    fireEvent.change(screen.getByLabelText("Summary"), { target: { value } });
    await vi.waitFor(() => expect(asked.length).toBe(n + 1), { timeout: 3000 });
  };
  await change("One");
  asked[1].fail();
  const why = screen.getByRole("dialog");
  await within(why).findByText("The disk is busy");
  await change("Two");
  asked[2].say("The new one");
  await within(why).findByText("The new one");
  asked[0].say("The old one");
  await new Promise((r) => setTimeout(r, 20));
  expect(within(why).queryByText("The old one")).toBeNull();
  expect(within(why).queryByText("The disk is busy")).toBeNull();
});
