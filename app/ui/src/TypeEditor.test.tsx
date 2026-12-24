import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { FieldDef } from "./bindings/FieldDef";
import type { TypeInfo } from "./bindings/TypeInfo";
import TypeEditor from "./TypeEditor";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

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

let info: TypeInfo;
const types = [
  { type_id: "living", key: "living", name: "Living being", count: 0, parent_type_id: null },
  { type_id: "chars", key: "chars", name: "Characters", count: 2, parent_type_id: null },
  { type_id: "factions", key: "factions", name: "Factions", count: 1, parent_type_id: null },
];
beforeEach(() => {
  info = {
    id: "chars",
    key: "characters",
    name: "Characters",
    parent_type_id: "living",
    schema_version: 4,
    fields: [f("title"), f("house", { kind: "reference", target_type: "factions" })],
    inherited: [{ from_type_id: "living", from_type_name: "Living being", field: f("lifespan", { kind: "date" }) }],
    entry_count: 2,
    child_count: 0,
  };
  invoke.mockReset();
  invoke.mockImplementation((cmd: string, args?: { fields: FieldDef[] }) => {
    const answers: Record<string, unknown> = {
      get_type: info,
      with_new_key: args?.fields,
      preview_type_change: [{ description: "Add field 'Rank' (rank)", entries_affected: 0 }],
      apply_type_change: { ...info, schema_version: 5 },
      list_entries: [{ id: "ilse", name: "Ilse", summary: "" }],
      get_entry: { id: "e1", name: "Edda", type_name: "Characters", box_caption: "", sources: "", author_notes: "", attachments: [], links: [{ id: "varn", name: "House Varn" }, { id: "fen", name: "" }], archived_links: [{ id: "old", name: "Old Ash" }], calculated: [{ key: "age", shown: "about 46", needs: [], about: true, how: "" }], attributes: '{"title": "Queen", "house": "varn", "allies": ["fen", "varn", "old", "lost"], "lifespan": {"to": {"entered": "year 970", "ticks": 354050}}}' },
    };
    return Promise.resolve(answers[cmd]);
  });
});
afterEach(cleanup);

const props = { typeId: "chars", timeline: "canon", types, onChanged: vi.fn(), onDeleted: vi.fn() };
const typeKey = (key: string) => {
  fireEvent.change(screen.getByLabelText("Key"), { target: { value: key } });
  fireEvent.blur(screen.getByLabelText("Key"));
};
const fieldList = () => screen.getByRole("list", { name: "Fields" });
const sentFields = () => (invoke.mock.calls.find((c) => c[0] === "apply_type_change")![1] as { fields: FieldDef[] }).fields;

test("shows_inherited_fields_locked_and_own_fields_in_order", async () => {
  render(<TypeEditor {...props} />);
  expect(await screen.findByText(/From Living being/)).toBeTruthy();
  const items = within(fieldList()).getAllByRole("button", { name: /^(Title|House|Lifespan)$/ });
  expect(items.map((b) => b.textContent)).toEqual(["Title", "House"]);
  expect(within(fieldList()).getByText("Lifespan")).toBeTruthy();
});

test("the_preview_fills_from_the_first_entry", async () => {
  render(<TypeEditor {...props} />);
  const preview = await screen.findByRole("complementary", { name: "Preview" });
  expect(await within(preview).findByText("Queen")).toBeTruthy();
  expect(within(preview).getByText("until year 970")).toBeTruthy();
});

test("adding_a_field_derives_its_key_from_the_label_then_review_and_apply", async () => {
  render(<TypeEditor {...props} />);
  fireEvent.click(await screen.findByRole("button", { name: "Add field" }));
  fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Rank Title" } });
  expect((screen.getByLabelText("Key") as HTMLInputElement).value).toBe("rank_title");
  fireEvent.click(screen.getByLabelText("Required"));
  fireEvent.click(screen.getByRole("button", { name: "Review and apply" }));
  const review = await screen.findByRole("dialog", { name: "Review changes" });
  expect(within(review).getByText("Add field 'Rank' (rank)")).toBeTruthy();
  fireEvent.click(within(review).getByRole("button", { name: "Apply" }));
  await vi.waitFor(() => expect(props.onChanged).toHaveBeenCalled());
  const call = invoke.mock.calls.find((c) => c[0] === "apply_type_change")!;
  expect(call[1]).toMatchObject({ id: "chars", baseVersion: 4 });
  const added = sentFields()[2];
  expect(added).toMatchObject({ key: "rank_title", label: "Rank Title", kind: "text", required: true });
});

test("an_existing_fields_key_does_not_follow_its_label", async () => {
  render(<TypeEditor {...props} />);
  fireEvent.click(within(await screen.findByRole("list", { name: "Fields" })).getByRole("button", { name: "Title" }));
  fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Rank" } });
  expect((screen.getByLabelText("Key") as HTMLInputElement).value).toBe("title");
});

test("kind_specific_settings_appear", async () => {
  render(<TypeEditor {...props} />);
  fireEvent.click(within(await screen.findByRole("list", { name: "Fields" })).getByRole("button", { name: "House" }));
  expect((screen.getByLabelText("Links to") as HTMLSelectElement).value).toBe("factions");
  fireEvent.click(screen.getByRole("button", { name: "Add field" }));
  fireEvent.change(screen.getByLabelText("Field type"), { target: { value: "enum" } });
  fireEvent.click(screen.getByRole("button", { name: "Add option" }));
  fireEvent.change(screen.getByLabelText("Option 1 label"), { target: { value: "Alive" } });
  fireEvent.click(screen.getByRole("button", { name: "Review and apply" }));
  fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Apply" }));
  await vi.waitFor(() => expect(sentFields()[2].options).toEqual([{ key: "alive", label: "Alive" }]));
});

test("reorder_and_remove_change_what_is_sent", async () => {
  render(<TypeEditor {...props} />);
  fireEvent.click(await screen.findByRole("button", { name: "Move House up" }));
  fireEvent.click(within(fieldList()).getByRole("button", { name: "Title" }));
  fireEvent.click(screen.getByRole("button", { name: "Remove field" }));
  fireEvent.click(screen.getByRole("button", { name: "Review and apply" }));
  fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Apply" }));
  await vi.waitFor(() => expect(sentFields().map((x) => x.key)).toEqual(["house"]));
});

test("discard_restores_the_saved_fields", async () => {
  render(<TypeEditor {...props} />);
  fireEvent.click(await screen.findByRole("button", { name: "Add field" }));
  fireEvent.click(screen.getByRole("button", { name: "Discard changes" }));
  expect(within(fieldList()).getAllByRole("button", { name: /^(Title|House)$/ }).length).toBe(2);
  expect(within(fieldList()).queryByRole("button", { name: "New field" })).toBeNull();
});

test("rename_and_delete_the_type", async () => {
  render(<TypeEditor {...props} />);
  const name = await screen.findByLabelText("Type name");
  fireEvent.change(name, { target: { value: "People" } });
  fireEvent.blur(name);
  expect(invoke).toHaveBeenCalledWith("rename_type", { id: "chars", name: "People" });
  fireEvent.click(screen.getByRole("button", { name: "Delete type" }));
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("delete_type", { id: "chars" }));
  await vi.waitFor(() => expect(props.onDeleted).toHaveBeenCalled());
});

test("core_refusals_are_shown", async () => {
  const base = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: unknown) =>
    cmd === "preview_type_change" ? Promise.reject({ kind: "InvalidType", message: "the field key 'x' is already used" }) : base(cmd, args),
  );
  render(<TypeEditor {...props} />);
  fireEvent.click(await screen.findByRole("button", { name: "Add field" }));
  fireEvent.click(screen.getByRole("button", { name: "Review and apply" }));
  expect((await screen.findByRole("alert")).textContent).toContain("already used");
});

test("the_review_scrolls_into_view", async () => {
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  render(<TypeEditor {...props} />);
  fireEvent.click(await screen.findByRole("button", { name: "Add field" }));
  fireEvent.click(screen.getByRole("button", { name: "Review and apply" }));
  await screen.findByRole("dialog");
  await vi.waitFor(() => expect(scroll).toHaveBeenCalled());
});

test("the_preview_keeps_a_renamed_fields_value_and_reloads_after_apply", async () => {
  render(<TypeEditor {...props} />);
  const preview = await screen.findByRole("complementary", { name: "Preview" });
  await within(preview).findByText("Queen");
  fireEvent.click(within(fieldList()).getByRole("button", { name: "Title" }));
  typeKey("rank");
  expect(within(preview).getByText("Queen")).toBeTruthy();
  const entryLoads = () => invoke.mock.calls.filter((c) => c[0] === "get_entry").length;
  const before = entryLoads();
  fireEvent.click(screen.getByRole("button", { name: "Review and apply" }));
  fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Apply" }));
  await vi.waitFor(() => expect(entryLoads()).toBeGreaterThan(before));
});

test("a_key_typed_by_hand_stops_following_the_label", async () => {
  render(<TypeEditor {...props} />);
  fireEvent.click(await screen.findByRole("button", { name: "Add field" }));
  typeKey("custom");
  fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Rank" } });
  expect((screen.getByLabelText("Key") as HTMLInputElement).value).toBe("custom");
});

test("option_keys_are_unique_and_never_empty", async () => {
  render(<TypeEditor {...props} />);
  fireEvent.click(await screen.findByRole("button", { name: "Add field" }));
  fireEvent.change(screen.getByLabelText("Field type"), { target: { value: "enum" } });
  fireEvent.click(screen.getByRole("button", { name: "Add option" }));
  fireEvent.click(screen.getByRole("button", { name: "Add option" }));
  fireEvent.change(screen.getByLabelText("Option 1 label"), { target: { value: "!!" } });
  fireEvent.change(screen.getByLabelText("Option 2 label"), { target: { value: "!!" } });
  fireEvent.click(screen.getByRole("button", { name: "Review and apply" }));
  fireEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Apply" }));
  await vi.waitFor(() => {
    const keys = sentFields()[2].options.map((o) => o.key);
    expect(keys.every((k) => k !== "")).toBe(true);
    expect(new Set(keys).size).toBe(2);
  });
});

test("changing_the_parent_keeps_unsaved_field_edits", async () => {
  render(<TypeEditor {...props} />);
  fireEvent.click(await screen.findByRole("button", { name: "Add field" }));
  fireEvent.change(screen.getByLabelText("Inherits from"), { target: { value: "" } });
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("set_type_parent", { id: "chars", parent: null }));
  await vi.waitFor(() => expect(invoke.mock.calls.filter((c) => c[0] === "get_type").length).toBe(2));
  await new Promise((r) => setTimeout(r, 0));
  expect(within(fieldList()).getByRole("button", { name: "New field" })).toBeTruthy();
});

test("a_preview_that_comes_after_more_typing_opens_nothing", async () => {
  const base = invoke.getMockImplementation()!;
  let answer = (_: unknown) => {};
  invoke.mockImplementation((cmd: string, args: unknown) => (cmd === "preview_type_change" ? new Promise((r) => (answer = r)) : base(cmd, args)));
  render(<TypeEditor {...props} />);
  fireEvent.click(await screen.findByRole("button", { name: "Add field" }));
  fireEvent.click(screen.getByRole("button", { name: "Review and apply" }));
  fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Rank" } });
  answer([{ description: "Add field", entries_affected: 0 }]);
  await new Promise((r) => setTimeout(r, 20));
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("a_refused_review_is_brought_into_view_and_focused", async () => {
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  const base = invoke.getMockImplementation()!;
  invoke.mockImplementation((cmd: string, args: unknown) => (cmd === "preview_type_change" ? Promise.reject({ kind: "InvalidType", message: "every field needs a label" }) : base(cmd, args)));
  render(<TypeEditor {...props} />);
  fireEvent.click(await screen.findByRole("button", { name: "Add field" }));
  fireEvent.change(screen.getByLabelText("Label"), { target: { value: "" } });
  (screen.getByRole("button", { name: "Review and apply" }) as HTMLElement).focus();
  fireEvent.click(screen.getByRole("button", { name: "Review and apply" }));
  // The scrolling is an effect: it can come a moment after the message itself.
  await vi.waitFor(() => expect(scroll.mock.contexts).toContain(screen.getByRole("alert")));
  expect(document.activeElement).toBe(screen.getByLabelText("Label"));
});

test("the_preview_names_linked_entries", async () => {
  info = { ...info, fields: [...info.fields, f("allies", { kind: "reference_list" }), f("rival", { kind: "reference" })] };
  render(<TypeEditor {...props} />);
  const preview = await screen.findByRole("complementary", { name: "Preview" });
  await within(preview).findAllByText("House Varn");
  const allies = within(preview).getByText("Allies").parentElement!.querySelector("dd")!;
  expect([...allies.children].map((l) => l.textContent)).toEqual(["(no name)", "House Varn", "Old Ash archived", "An entry that is archived, deleted or not part of this timeline"]);
  expect(within(preview).getByText("Rival").parentElement!.textContent).toBe("Rival—");
});
