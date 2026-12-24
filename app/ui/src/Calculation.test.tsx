import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createRef } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Checked } from "./bindings/Checked";
import type { FieldDef } from "./bindings/FieldDef";
import type { Offer } from "./bindings/Offer";
import TypeEditor, { type FieldMenu, newKeep } from "./TypeEditor";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const f = (key: string, extra: Partial<FieldDef> = {}): FieldDef => ({ id: `f-${key}`, key, label: key[0].toUpperCase() + key.slice(1), kind: "text", required: false, indexed: false, min: null, max: null, pattern: null, options: [], target_type: null, ...extra });
const o = (text: string, label: string, sort: string, more: Partial<Offer> = {}): Offer => ({ text, label, sort, options: [], within: [], ...more });
const inner = [o("._name", "Name", "text"), o(".words", "Words", "text"), o(".taxed", "Taxed", "yes_no")];
const offers = [o("entry._name", "Name", "text"), o("entry._from", "From", "date"), o("entry._to", "To", "date"), o("entry.sons", "Sons", "number"), o("entry.house", "House", "entry", { within: inner }), o("entry.fiefs", "Fiefs", "list", { within: inner })];
const result = (key: string, more = {}) => ({ key, shown: "", needs: [], about: false, how: "", ...more });

let fields: FieldDef[];
let answer: (field: FieldDef) => Partial<Checked>;
beforeEach(() => {
  fields = [f("sons", { kind: "number" }), f("age", { kind: "calculated", calculation: { expression: "years(entry._from, entry._to)", chosen: { recipe: "between", blanks: ["years", "entry._from", "entry._to"] } } })];
  answer = (field) => ({
    reads: [{ text: "Whole years from ", name: false }, { text: "From", name: true }],
    examples: [
      { id: "aldric", name: "Aldric I", calculated: [result(field.key, { shown: "about 58", about: true })] },
      { id: "joren", name: "Joren", calculated: [result(field.key, { needs: ["To"] })] },
    ],
  });
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: { fields: FieldDef[]; fieldId: string; id: string }) => {
    if (cmd === "check_calculation") {
      const field = args.fields.find((x) => x.id === args.fieldId)!;
      return { mistakes: [], reads: [], examples: [], offers, ...(field.calculation?.expression ? answer(field) : { mistakes: [{ start: 0, end: 0, message: "There is nothing here yet.", instead: null }] }) };
    }
    return {
      get_type: { id: "person", key: "person", name: "Person", parent_type_id: null, schema_version: 1, fields, inherited: [{ from_type_id: "being", from_type_name: "Being", field: f("span", { kind: "calculated" }) }], entry_count: 2, child_count: 0 },
      list_entries: [{ id: "aldric", name: "Aldric I", summary: "" }],
      get_entry: { id: args?.id, name: args?.id === "joren" ? "Joren" : "Aldric I", type_name: "Person", attributes: '{"sons":3}', calculated: [], links: [], archived_links: [], box_caption: "", sources: "", author_notes: "", attachments: [] },
      preview_type_change: [],
    }[cmd];
  });
});
afterEach(cleanup);

const menu = createRef<FieldMenu | null>();
const keep = () => ({ ...newKeep(), selected: "f-age" as string | null });
const show = async (kept = keep()) => {
  render(<TypeEditor keep={kept} menu={menu} typeId="person" timeline="canon" types={[]} onChanged={vi.fn()} onDeleted={vi.fn()} onEditType={vi.fn()} />);
  await screen.findByText("With your entries", undefined, { timeout: 4000 });
  return kept;
};
const checked = () => invoke.mock.calls.filter((c) => c[0] === "check_calculation").map((c) => c[1].fields.find((x: FieldDef) => x.id === c[1].fieldId).calculation?.expression);
const pick = (label: string, text: string) => {
  const select = screen.getByLabelText(label) as HTMLSelectElement;
  fireEvent.change(select, { target: { value: [...select.options].find((x) => x.text === text)!.value } });
};
const now = (kept: { fields?: unknown[] }) => (kept.fields as FieldDef[] | undefined)?.find((x) => x.id === "f-age")?.calculation;
const names = (label: string) => [...(screen.getByLabelText(label) as HTMLSelectElement).options].map((x) => x.text);
const press = (name: string | RegExp) => fireEvent.click(screen.getByRole("button", { name }));

test("a_calculation_is_chosen_and_its_blanks_offer_only_what_fits", async () => {
  const kept = await show();
  expect(screen.getByRole("button", { name: /^Time between/ }).getAttribute("aria-pressed")).toBe("true");
  expect(names("From which date")).toEqual(["From", "To"]);
  pick("Years or days", "days");
  expect(now(kept)).toEqual({ expression: "days(entry._from, entry._to)", chosen: { recipe: "between", blanks: ["days", "entry._from", "entry._to"] } });
  press(/^Reckon with numbers/);
  expect(names("First number")).toEqual(["Sons"]);
  pick("How to reckon", "divided by");
  fireEvent.change(screen.getByLabelText("Your number"), { target: { value: "2,5" } });
  expect(now(kept)!.expression).toBe("entry.sons / 2.5");
  // While the number is unfinished there is no calculation, and nothing calls that a mistake.
  fireEvent.change(screen.getByLabelText("Your number"), { target: { value: "" } });
  expect(now(kept)!.expression).toBe("");
  expect(screen.getByText("Fill in the blanks, and the results appear here.")).toBeTruthy();
  press(/^Count linked/);
  expect(names("All or only some")).toEqual(["(all of them)", "where Taxed is yes"]);
  pick("All or only some", "where Taxed is yes");
  expect(now(kept)!.expression).toBe("count(entry.fiefs.filter(x, x.taxed))");
  press(/^Take from/);
  expect(now(kept)!.expression).toBe("entry.house.words");
  press(/^One thing/);
  pick("How to compare", "is at least");
  fireEvent.change(screen.getByLabelText("Compared with"), { target: { value: "" } });
  fireEvent.change(screen.getByLabelText("Compared with"), { target: { value: "16" } });
  fireEvent.change(screen.getByLabelText("If so"), { target: { value: 'an "adult"' } });
  expect(now(kept)!.expression).toBe('entry.sons >= 16 ? "an \\"adult\\"" : "No"');
  pick("What it depends on", "Name");
  expect(now(kept)!.expression).toContain("has(entry._name) ? ");
});

test("results_come_from_the_entries_and_one_can_be_put_in_the_preview", async () => {
  await show();
  const preview = screen.getByRole("complementary", { name: "Preview" });
  expect(await within(preview).findByText("Preview: Aldric I")).toBeTruthy();
  expect(within(preview).getByText("about 58")).toBeTruthy();
  expect(screen.getAllByText("empty: To isn't filled in")).toHaveLength(1);
  expect(screen.getByText(/^“About” means/)).toBeTruthy();
  press("Joren");
  expect(await within(preview).findByText("Preview: Joren")).toBeTruthy();
  expect(screen.getAllByText("empty: To isn't filled in")).toHaveLength(2);
});

test("one_written_by_hand_opens_as_text_and_says_what_it_reads_as", async () => {
  fields[1].calculation = { expression: "entry.sons * 2" };
  const kept = await show();
  const box = screen.getByLabelText("The calculation") as HTMLTextAreaElement;
  expect(box.value).toBe("entry.sons * 2");
  expect(document.getElementById(box.getAttribute("aria-describedby")!)!.textContent).toBe("Reads as Whole years from From");
  box.setSelectionRange(0, 0);
  press("Fiefs");
  expect(now(kept)).toEqual({ expression: "count(entry.fiefs)entry.sons * 2" });
  press("Choose");
  expect(screen.getByText(/written by hand/)).toBeTruthy();
  press(/^Age in a year/);
  expect(now(kept)!.expression).toBe("years(entry._from, inYear(1100))");
  // As text, it still knows what it was chosen from until it is changed.
  press("Write it yourself");
  expect(now(kept)!.chosen).toBeTruthy();
  fireEvent.change(screen.getByLabelText("The calculation"), { target: { value: "1" } });
  expect(now(kept)).toEqual({ expression: "1" });
});

test("a_mistake_is_marked_at_its_place_with_its_remedy", async () => {
  fields[1].calculation = { expression: "entry.sons" };
  const kept = await show();
  answer = (field) => (field.calculation!.expression.includes("died") ? { mistakes: [{ start: 25, end: 29, message: "Person has no field called “died”.", instead: "_to" }] } : { reads: [{ text: "Fine", name: false }] });
  const box = screen.getByLabelText("The calculation");
  fireEvent.change(box, { target: { value: "years(entry._from, entry.died)" } });
  fireEvent.change(box, { target: { value: "years(entry._from, entry.died) " } });
  const told = await screen.findByText("Person has no field called “died”.");
  expect(checked()).not.toContain("years(entry._from, entry.died)");
  expect([box.getAttribute("aria-invalid"), document.getElementById(box.getAttribute("aria-describedby")!)]).toEqual(["true", told]);
  expect(document.querySelector(".expr .wrong")!.textContent).toBe("died");
  expect(screen.getByText("Results come back once the calculation can be read.")).toBeTruthy();
  const review = screen.getByRole("button", { name: "Review and apply" });
  expect(review.getAttribute("aria-disabled")).toBe("true");
  fireEvent.click(review);
  expect(invoke.mock.calls.some((c) => c[0] === "preview_type_change")).toBe(false);
  press("Use To instead");
  expect(now(kept)!.expression).toBe("years(entry._from, entry._to) ");
  await waitFor(() => expect(review.getAttribute("aria-disabled")).toBe("false"));
});

test("an_answer_to_an_older_text_is_dropped", async () => {
  fields[1].calculation = { expression: "entry.sons" };
  await show();
  let late = (_: unknown) => {};
  const old = invoke.getMockImplementation()!;
  invoke.mockImplementationOnce(() => new Promise((done) => (late = done)));
  const box = screen.getByLabelText("The calculation");
  fireEvent.change(box, { target: { value: "entry.no" } });
  await waitFor(() => expect(invoke.mock.calls.at(-1)![1].fields[1].calculation.expression).toBe("entry.no"));
  invoke.mockImplementation(old);
  fireEvent.change(box, { target: { value: "entry.sons + 1" } });
  await act(async () => late({ mistakes: [{ start: 0, end: 5, message: "Old news", instead: null }], reads: [], examples: [], offers }));
  await waitFor(() => expect(checked()).toContain("entry.sons + 1"));
  expect(screen.queryByText("Old news")).toBeNull();
});

test("a_new_calculated_field_starts_with_a_sentence", async () => {
  const kept = await show();
  const kind = () => screen.getByLabelText("Field type") as HTMLSelectElement;
  act(() => menu.current!("f-age")[2][1].run());
  await waitFor(() => expect((kept.fields?.at(-1) as FieldDef | undefined)?.calculation?.expression).toBe("years(entry._from, entry._to)"));
  expect(screen.getByLabelText("From which date")).toBeTruthy();
  expect(kind().value).toBe("calculated");
  // Any field can become one, or stop being one.
  fireEvent.change(kind(), { target: { value: "number" } });
  expect(screen.queryByText("How it is worked out")).toBeNull();
});

const list = () => within(screen.getByRole("list", { name: "Fields" }));
/** The core's part, for calculations as simple as these. */
const answerKeys = () => {
  const plain = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: { fields: FieldDef[]; fieldId: string; key: string }) => {
    if (cmd !== "with_new_key") return plain(cmd, args);
    if (!/^[a-z]\w*$/.test(args.key)) throw { kind: "InvalidType", message: `'${args.key}' isn't a valid key` };
    const old = args.fields.find((x) => x.id === args.fieldId)!.key;
    return args.fields.map((x) => ({ ...x, ...(x.calculation ? { calculation: JSON.parse(JSON.stringify(x.calculation).replaceAll(`entry.${old}`, `entry.${args.key}`)) } : {}) }));
  });
};
const asked = () => invoke.mock.calls.filter((c) => c[0] === "with_new_key").map((c) => [c[1].fields.find((x: FieldDef) => x.id === c[1].fieldId).key, c[1].key]);

test("a_new_key_goes_into_the_calculations_once_its_box_is_left", async () => {
  answerKeys();
  const kept = await show();
  press(/^Reckon with numbers/);
  fireEvent.click(list().getByRole("button", { name: "Sons" }));
  const key = screen.getByLabelText<HTMLInputElement>("Key");
  // Neither an empty box nor half a key gets anywhere.
  for (const value of ["", "sons (o", "he", "heirs"]) fireEvent.change(key, { target: { value } });
  expect(now(kept)!.expression).toBe("entry.sons + 1");
  expect(asked()).toEqual([]);
  fireEvent.blur(key);
  await waitFor(() => expect(now(kept)).toEqual({ expression: "entry.heirs + 1", chosen: { recipe: "reckon", blanks: ["entry.heirs", "+", "1"] } }));
  expect(asked()).toEqual([["sons", "heirs"]]);

  fireEvent.change(key, { target: { value: "sons (o" } });
  fireEvent.blur(key);
  expect((await screen.findByRole("alert")).textContent).toBe("'sons (o' isn't a valid key");
  expect(key.value).toBe("heirs");
  expect(now(kept)!.expression).toBe("entry.heirs + 1");
});

test("review_waits_for_the_new_key", async () => {
  fields[1].calculation = { expression: "entry.sons + 1" };
  answerKeys();
  await show();
  fireEvent.click(list().getByRole("button", { name: "Sons" }));
  const leave = (value: string) => {
    fireEvent.change(screen.getByLabelText("Key"), { target: { value } });
    fireEvent.blur(screen.getByLabelText("Key"));
    press("Review and apply");
  };
  const previews = () => invoke.mock.calls.filter((c) => c[0] === "preview_type_change");
  leave("no good");
  await screen.findByRole("alert");
  expect(previews()).toEqual([]);
  leave("heirs");
  await screen.findByRole("dialog");
  expect(previews()[0][1].fields[1].calculation.expression).toBe("entry.heirs + 1");
});

test("a_new_fields_key_stays_once_a_calculation_uses_it", async () => {
  const kept = await show();
  press(/^Reckon with numbers/);
  fields = kept.fields as FieldDef[];
  press("Add field");
  fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Sons-in-law" } });
  const key = () => screen.getByLabelText<HTMLInputElement>("Key").value;
  expect(key()).toBe("sons_in_law");
  fireEvent.click(list().getByRole("button", { name: "Age Calculated" }));
  press("Write it yourself");
  fireEvent.change(screen.getByLabelText("The calculation"), { target: { value: "entry.sons_in_law" } });
  fireEvent.click(list().getByRole("button", { name: "Sons-in-law" }));
  fireEvent.change(screen.getByLabelText("Label"), { target: { value: "In-laws" } });
  expect(key()).toBe("sons_in_law");
});

test("a_sentence_nothing_fitted_is_filled_once_something_does", async () => {
  const all = offers.splice(3);
  try {
    const kept = await show();
    press(/^Reckon with numbers/);
    expect(screen.getByText(/^This needs a field with a number/)).toBeTruthy();
    offers.push(...all);
    press("Add field");
    fireEvent.click(list().getByRole("button", { name: "Age Calculated" }));
    await waitFor(() => expect(now(kept)!.expression).toBe("entry.sons + 1"));
    expect(screen.queryByText(/^This needs a field with a number/)).toBeNull();
  } finally {
    if (offers.length < 4) offers.push(...all);
  }
});

test("another_parent_is_another_try", async () => {
  await show();
  const before = checked().length;
  fireEvent.change(screen.getByLabelText("Inherits from"), { target: { value: "" } });
  await waitFor(() => expect(checked().length).toBe(before + 1));
});

test("a_right_click_on_a_field_offers_everything", async () => {
  const kept = await show();
  const row = screen.getByRole("button", { name: "Age Calculated" }).closest("li")!;
  expect(row.dataset).toMatchObject({ picture: "field:f-age", name: "Age" });
  const labels = (id: string) => menu.current!(id).map((g) => g.map((i) => i.label));
  expect(labels("f-age")).toEqual([
    ["Edit this field", "Move up", "Move down", "Remove field"],
    ["Choose a calculation", "Write it yourself", "Copy the calculation"],
    ["Add field", "Add a calculated field", "Add heading"],
    ["Review and apply", "Discard changes"],
  ]);
  expect(labels("f-sons")[1]).toEqual([]);
  expect(labels("f-span")[0]).toEqual(["Edit it in Being"]);
  act(() => menu.current!("f-age")[1][1].run());
  expect(screen.getByLabelText("The calculation")).toBeTruthy();
  act(() => menu.current!("f-age")[0][1].run());
  expect((kept.fields as FieldDef[]).map((x) => x.key)).toEqual(["age", "sons"]);
  act(() => menu.current!("f-age")[0][3].run());
  expect((kept.fields as FieldDef[]).map((x) => x.key)).toEqual(["sons"]);
});
