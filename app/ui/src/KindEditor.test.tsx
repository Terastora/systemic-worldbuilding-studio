import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { RelationshipType } from "./bindings/RelationshipType";
import type { TypeInfo } from "./bindings/TypeInfo";
import KindEditor from "./KindEditor";
import { newKeep } from "./TypeEditor";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const sex = { id: "f-sex", key: "sex", label: "Sex", kind: "enum" as const, required: false, indexed: false, min: null, max: null, pattern: null, options: [{ key: "f", label: "Female" }, { key: "m", label: "Male" }], target_type: null };
const info = (id: string, name: string, parent: string | null): TypeInfo => ({ id, key: id, name, parent_type_id: parent, schema_version: 1, fields: id === "person" ? [sex] : [], inherited: parent === "person" ? [{ from_type_id: "person", from_type_name: "Person", field: sex }] : [], entry_count: 1, child_count: 0 });
const infos: Record<string, TypeInfo> = { person: info("person", "Person", null), noble: info("noble", "Noble", "person"), holding: info("holding", "Holding", null) };
const types = Object.values(infos).map((t) => ({ type_id: t.id, key: t.key, name: t.name, parent_type_id: t.parent_type_id, count: 1 }));
let parentage: RelationshipType;
const entry = (id: string, name: string, attributes: string) => ({ id, type_id: "noble", name, attributes });
const end = (id: string, name: string) => ({ id, name, type_name: "Noble", archived: false });
const pair = { source: end("aldric", "Aldric II"), target: end("edda", "Edda"), forward: "father of", inverse: "daughter of" };
beforeEach(() => {
  parentage = {
    id: "parentage", key: "parentage", name: "Parentage", forward_label: "parent of", inverse_label: "child of",
    wording: { forward_past: "", inverse_past: "", by_field: { field: "f-sex", words: { f: { forward: "mother of", inverse: "daughter of" } } } },
    directed: true, acyclic: true, source_must_exist: false, target_must_exist: false, allowed_source_types: ["person"], allowed_target_types: ["person"],
    max_sources: 2, max_targets: null, fields: [], used: 7,
  };
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: Record<string, string> = {}) => {
    if (cmd === "delete_relationship_type") throw { kind: "Refused", message: "Parentage is still used by 7 relationship(s), counting every timeline" };
    return ({
      relationship_types: [parentage],
      get_type: infos[args.typeId ?? args.id],
      list_entries: args.typeId === "noble" ? [{ id: "edda", name: "Edda" }, { id: "aldric", name: "Aldric II" }] : [],
      relationships_of_kind: [pair],
      get_entry: args.id === "aldric" ? entry("aldric", "Aldric II", '{"sex":"m"}') : entry("edda", "Edda", '{"sex":"f"}'),
      preview_relationship_type: [{ description: "Types that aren't allowed", entries_affected: 2 }],
      save_relationship_type: { ...parentage, name: "Descent" },
    } as Record<string, unknown>)[cmd];
  });
});
afterEach(cleanup);

const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 30))));
const onSaved = vi.fn();
const show = async (id = "parentage") => {
  render(<KindEditor kindId={id} timeline="canon" types={types} onSaved={onSaved} onDeleted={() => {}} />);
  await settle();
};
const value = (label: string) => screen.getByLabelText<HTMLInputElement>(label).value;
const calls = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd);
const sent = () => (calls("save_relationship_type")[0][1] as { kind: RelationshipType }).kind;
const click = async (name: string | RegExp) => {
  fireEvent.click(screen.getByRole("button", { name }));
  await settle();
};

test("shows_the_link_its_rules_and_words", async () => {
  await show();
  expect(value("Name of this kind")).toBe("Parentage");
  expect(screen.getByText("7 relationships")).toBeTruthy();
  expect(value("From the first side")).toBe("parent of");
  expect(value("From the other side")).toBe("child of");
  expect(screen.getAllByRole("button", { name: "Remove Person" }).length).toBe(2);
  expect(screen.getAllByText("Noble too: child types count").length).toBe(2);
  expect(value("Female, parent of")).toBe("mother of");
  expect(value("Male, child of")).toBe("");
  expect(value("How many at most, other side")).toBe("2");
  expect(value("Choose a field")).toBe("f-sex");
});

test("how_it_reads_uses_real_entries_and_follows_typing", async () => {
  await show();
  const reads = () => within(screen.getByRole("list", { name: "How it reads" })).getAllByRole("listitem").map((li) => li.textContent);
  expect(calls("relationships_of_kind")[0][1]).toMatchObject({ timeline: "canon", kind: "parentage" });
  // The core's words while the wording is as saved, the draft's once it changed.
  expect(reads()).toEqual(["Aldric II: father of Edda", "Edda: daughter of Aldric II"]);
  fireEvent.change(screen.getByLabelText("Female, child of"), { target: { value: "heir of" } });
  expect(reads()).toEqual(["Aldric II: parent of Edda", "Edda: heir of Aldric II"]);
  expect(calls("preview_relationship_type").length).toBe(0);
});

test("without_relationships_the_example_puts_each_side_where_it_belongs", async () => {
  parentage.used = 0;
  parentage.allowed_target_types = ["holding"];
  const lists: Record<string, { id: string; name: string }[]> = { noble: [{ id: "edda", name: "Edda" }, { id: "aldric", name: "Aldric II" }], holding: [{ id: "land", name: "Orrenmark" }] };
  const before = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: Record<string, string>) =>
    cmd === "relationships_of_kind" ? [] : cmd === "list_entries" ? (lists[args.typeId] ?? []) : cmd === "get_entry" ? entry(args.id, args.id === "land" ? "Orrenmark" : "Edda", "{}") : before(cmd, args),
  );
  await show();
  expect(screen.getByRole("list", { name: "How it reads" }).textContent).toBe("Edda: parent of OrrenmarkOrrenmark: child of Edda");
});

test("unsaved_wording_keeps_the_past_form_of_an_ended_relationship", async () => {
  parentage.wording = { forward_past: "was father of", inverse_past: "was child of", by_field: null };
  const before = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: Record<string, string>) => (cmd === "relationships_of_kind" ? [{ ...pair, forward: "was father of", inverse: "was child of" }] : before(cmd, args)));
  await show();
  fireEvent.change(screen.getByLabelText("Past form, other side"), { target: { value: "once child of" } });
  expect(screen.getByRole("list", { name: "How it reads" }).textContent).toBe("Aldric II: was father of EddaEdda: once child of Aldric II");
});

test("a_damaged_kind_shows_why_instead_of_the_form_and_can_go_when_unused", async () => {
  parentage.damaged = "The kind of relationship Parentage is damaged: bad rules";
  await show();
  expect(screen.getByText(parentage.damaged)).toBeTruthy();
  expect(screen.queryByRole("textbox")).toBeNull();
  expect(screen.queryByRole("button")).toBeNull();
  cleanup();
  parentage.used = 0;
  await show();
  expect(screen.getAllByRole("button").map((b) => b.textContent?.trim())).toEqual(["Delete kind"]);
});

test("review_then_apply_saves_what_is_on_the_page", async () => {
  await show();
  fireEvent.change(screen.getByLabelText("Name of this kind"), { target: { value: "Descent" } });
  fireEvent.change(screen.getByLabelText("From the first side"), { target: { value: "forebear of" } });
  expect(calls("preview_relationship_type").length).toBe(0);
  await click("Review and apply");
  const review = screen.getByRole("dialog", { name: "Review changes" });
  expect(review.textContent).toContain("Types that aren't allowed · 2 relationships");
  expect(calls("save_relationship_type").length).toBe(0);
  await click("Apply");
  expect(sent().name).toBe("Descent");
  expect(sent().forward_label).toBe("forebear of");
  expect(onSaved).toHaveBeenCalled();
});

test("same_from_both_sides_leaves_one_wording_and_no_circle_rule", async () => {
  await show();
  fireEvent.click(screen.getByLabelText(/^It is the same from both sides/));
  expect(screen.queryByLabelText("From the other side")).toBeNull();
  expect(screen.getByLabelText<HTMLInputElement>(/^It never runs in a circle/).disabled).toBe(true);
  await click("Review and apply");
  await click("Apply");
  expect(sent().directed).toBe(false);
  expect(sent().acyclic).toBe(false);
});

test("applying_twice_saves_once", async () => {
  await show("");
  fireEvent.change(screen.getByLabelText("Name of this kind"), { target: { value: "Marriage" } });
  await click("Review and apply");
  const apply = screen.getByRole("button", { name: "Apply" });
  fireEvent.click(apply);
  fireEvent.click(apply);
  fireEvent.click(screen.getByRole("button", { name: "Review and apply" }));
  await settle();
  expect(calls("save_relationship_type").length).toBe(1);
  expect(calls("preview_relationship_type").length).toBe(1);
});

test("editing_closes_the_review", async () => {
  await show();
  fireEvent.change(screen.getByLabelText("Name of this kind"), { target: { value: "x" } });
  await click("Review and apply");
  const name = screen.getByLabelText("Name of this kind");
  name.focus();
  fireEvent.change(name, { target: { value: "xy" } });
  await settle();
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(document.activeElement).toBe(name);
});

test("changing_the_field_and_back_keeps_the_typed_words", async () => {
  await show();
  const change = (field: string) => fireEvent.change(screen.getByLabelText("Choose a field"), { target: { value: field } });
  change("");
  change("f-sex");
  expect(value("Female, parent of")).toBe("mother of");
});

test("a_key_typed_by_hand_stays_after_the_page_was_left", async () => {
  const keep = newKeep();
  const page = () => render(<KindEditor kindId="" keep={keep} timeline="canon" types={types} onSaved={onSaved} onDeleted={() => {}} />);
  const first = page();
  await settle();
  await click("Add a field");
  fireEvent.change(screen.getByLabelText("Key"), { target: { value: "gift" } });
  first.unmount();
  page();
  await settle();
  await click("New field");
  fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Dowry" } });
  expect(value("Key")).toBe("gift");
});

test("a_type_is_added_by_choosing_it_and_removing_one_keeps_the_focus", async () => {
  await show();
  const add = () => screen.getAllByRole("button", { name: "Add a type…" })[0];
  fireEvent.click(add());
  expect(add().getAttribute("aria-expanded")).toBe("true");
  await click("Holding");
  expect(screen.getByRole("button", { name: "Remove Holding" })).toBeTruthy();
  expect(document.activeElement).toBe(add());
  screen.getByRole("button", { name: "Remove Holding" }).focus();
  await click("Remove Holding");
  expect(document.activeElement).toBe(add());
});

test("discard_goes_back_to_what_is_saved", async () => {
  await show();
  fireEvent.change(screen.getByLabelText("Name of this kind"), { target: { value: "x" } });
  await click("Discard");
  expect(value("Name of this kind")).toBe("Parentage");
});

test("discard_forgets_the_words_typed_for_a_field", async () => {
  parentage.wording.by_field = null;
  await show();
  const change = (field: string) => fireEvent.change(screen.getByLabelText("Choose a field"), { target: { value: field } });
  change("f-sex");
  fireEvent.change(screen.getByLabelText("Female, parent of"), { target: { value: "dam of" } });
  change("");
  await click("Discard");
  change("f-sex");
  expect(value("Female, parent of")).toBe("");
});

test("deleting_a_used_kind_says_why_not", async () => {
  await show();
  await click("Delete kind");
  expect(screen.getByRole("alert").textContent).toMatch(/still used by 7/);
});

test("a_new_kind_gets_a_field_of_its_own_without_links", async () => {
  await show("");
  expect(screen.queryByRole("button", { name: "Delete kind" })).toBeNull();
  await click("Add a field");
  const kinds = within(screen.getByLabelText("Field type")).getAllByRole("option").map((o) => o.textContent);
  expect(kinds).not.toContain("Link to an entry");
  fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Dowry" } });
  fireEvent.change(screen.getByLabelText("Name of this kind"), { target: { value: "Marriage" } });
  await click("Review and apply");
  await click("Apply");
  expect(sent().id).toBe("");
  expect(sent().fields.map((f) => f.key)).toEqual(["dowry"]);
});

test("damaged_values_from_an_import_do_not_break_the_page", async () => {
  parentage.wording.by_field = { field: "gone", words: {} };
  parentage.allowed_source_types = ["no-such-type"];
  parentage.max_sources = 40;
  await show();
  expect(value("How many at most, other side")).toBe("40");
  expect(value("Choose a field")).toBe("gone");
});

test("a_refused_review_is_brought_into_view_and_the_empty_box_gets_the_focus", async () => {
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  const before = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: Record<string, string>) => {
    if (cmd === "preview_relationship_type") throw { kind: "Refused", message: "Parentage: say how it reads from each side" };
    return before(cmd, args);
  });
  await show();
  fireEvent.change(screen.getByLabelText("From the other side"), { target: { value: "" } });
  await click("Review and apply");
  expect(screen.getByRole("alert").textContent).toContain("say how it reads");
  expect(scroll.mock.contexts).toContain(screen.getByRole("alert"));
  expect(document.activeElement).toBe(screen.getByLabelText("From the other side"));
});

test("the_review_of_a_new_kind_says_that_it_is_new", async () => {
  const before = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: Record<string, string>) => (cmd === "preview_relationship_type" ? [] : before(cmd, args)));
  await show("");
  fireEvent.change(screen.getByLabelText("From the first side"), { target: { value: "sworn enemy of" } });
  fireEvent.change(screen.getByLabelText("From the other side"), { target: { value: "hated by" } });
  await click("Review and apply");
  const review = screen.getByRole("dialog");
  expect(review.textContent).toContain("A new kind: sworn enemy of / hated by");
  expect(review.textContent).not.toContain("Nothing will be pointed out");
});
