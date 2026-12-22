import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Entry } from "./bindings/Entry";
import type { FieldDef } from "./bindings/FieldDef";
import type { UniverseInfo } from "./bindings/UniverseInfo";
import { openPages, typeBody } from "./testing";
import Workspace from "./Workspace";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));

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
    dates_meta: "{}",
    linked_from: [],
    links: [],
    archived: false,
    own_version: true,
    aliases: [],
    tags: [],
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
      calendar_year_days: 365,
      list_archived: [],
      create_entry: { ...ilse, id: "new1", name: "Untitled entry", attributes: "{}" },
      delete_entry: { deleted: false, referrers: [{ id: "oren", name: "Oren the Elder", via: "field house" }] },
    };
    return Promise.resolve(answers[cmd]);
  });
});
afterEach(cleanup);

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
  await vi.waitFor(() => expect(JSON.parse(lastPatch().dates_meta as string)).toEqual({ from: { entered: "year 389", ticks: 141985 } }), { timeout: 2000 });
  fireEvent.change(within(details()).getByLabelText("To"), { target: { value: "sometime" } });
  expect(within(details()).getByText(/Use "year N" or "year N day D"/)).toBeTruthy();
  // Kept as typed, never thrown away; the core flags it.
  await vi.waitFor(() => expect(JSON.parse(lastPatch().dates_meta as string).to).toEqual({ entered: "sometime", ticks: null }), { timeout: 2000 });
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
  fireEvent.click(await screen.findByRole("button", { name: "Open Characters, 1 entry" }));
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
  fireEvent.click(await screen.findByRole("button", { name: "Open Characters, 1 entry" }));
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
    if (cmd === "restore_revision") return Promise.resolve({ entry: (ilse = { ...ilse, dates_meta: '{"from":{"entered":"year 389","ticks":1}}' }), problems: [] });
    return plain(cmd, args);
  });
  await edit();
  const from = (await within(details()).findByLabelText("From")) as HTMLInputElement;
  fireEvent.change(from, { target: { value: "year 500 " } });
  expect(from.value).toBe("year 500 ");
  fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
  await screen.findByText("Undone: Dates");
  expect(from.value).toBe("year 389");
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
  await openIlse();
  fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
  await screen.findByText(/the timeline it comes from/);
  expect(invoke.mock.calls.some((c) => c[0] === "restore_revision")).toBe(false);
});
