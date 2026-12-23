import { expect, test } from "vitest";
import type { Offer } from "./bindings/Offer";
import { coloured } from "./Calculation";
import { build, chosenOf, compared, conditions, first, firstCondition, make, quoted, RECIPES, rekeyed, unquoted } from "./recipes";

const o = (text: string, sort: string, more: Partial<Offer> = {}): Offer => ({ text, label: text.replace(/^(entry)?\._?/, ""), sort, options: [], within: [], ...more });
const inner = [o("._name", "text"), o(".words", "text"), o(".rank", "choice", { options: [{ key: "elder", label: "Elder" }] }), o(".taxed", "yes_no")];
const offers = [o("entry._name", "text"), o("entry._from", "date"), o("entry._to", "date"), o("entry.sons", "number"), o("entry.house", "entry", { within: inner }), o("entry.fiefs", "list", { within: inner })];

test("each_recipe_starts_with_what_fits", () => {
  expect(RECIPES.map((r) => build(r, first(r, offers)))).toEqual([
    "years(entry._from, entry._to)",
    "years(entry._from, inYear(1100))",
    "entry.sons + 1",
    "count(entry.fiefs)",
    "entry.house.words",
    'entry.sons < 10 ? "Yes" : "No"',
  ]);
  // Without a number, a link or a list there is a blank, and no calculation.
  expect((["reckon", "count", "take"] as const).map((r) => build(r, first(r, offers.slice(0, 3))))).toEqual(["", "", ""]);
  expect(build("either", first("either", offers.slice(0, 1)))).toBe('has(entry._name) ? "Yes" : "No"');
});

test("only_what_still_gives_the_same_text_counts_as_chosen", () => {
  const made = make("count", ["entry.fiefs", "entry.fiefs"]);
  expect(chosenOf(made)).toEqual(made.chosen);
  expect(chosenOf({ ...made, expression: "count(entry.fiefs) " })).toBeUndefined();
  expect(chosenOf({ expression: "1", chosen: { recipe: "from a newer app", blanks: ["1"] } })).toBeUndefined();
  expect(chosenOf({ expression: "1" })).toBeUndefined();
});

test("texts_conditions_and_comparisons", () => {
  for (const text of ["child", 'a "quoted" \\ word', ""]) expect(unquoted(quoted(text))).toBe(text);
  expect(unquoted('"a" + "b"')).toBeNull();
  expect(conditions(offers[5])).toEqual([
    { label: "rank", option: "Elder", text: 'x.rank == "elder"' },
    { label: "taxed", text: "x.taxed" },
  ]);
  expect(firstCondition(o("entry.alive", "yes_no"))).toBe("entry.alive");
  expect(firstCondition(o("entry.rank", "choice"))).toBe("has(entry.rank)");
  expect(compared("entry.sons", "entry.sons >= 10")).toEqual({ sign: ">=", value: "10" });
  expect(compared("entry.sons", "has(entry.sons)")).toEqual({ sign: "", value: "" });
});

test("a_new_key_goes_into_calculations_that_arent_saved", () => {
  const c = { expression: "entry.age + entry.age_at_death + x.age", chosen: { recipe: "reckon", blanks: ["entry.age", "+"] } };
  expect(rekeyed(c, "age", "years")).toEqual({ expression: "entry.years + entry.age_at_death + x.age", chosen: { recipe: "reckon", blanks: ["entry.years", "+"] } });
  expect(rekeyed({ expression: "entry.age" }, "age", "in").expression).toBe('entry["in"]');
  expect(rekeyed({ expression: 'entry["in"] + 1' }, "in", "age").expression).toBe("entry.age + 1");
});

test("functions_texts_and_mistakes_are_marked", () => {
  const wrong = (start: number, end: number) => ({ start, end, message: "", instead: null });
  const told = (text: string, m = [] as ReturnType<typeof wrong>[]) => coloured(text, m).map((p) => (p.as ? `[${p.as} ${p.text}]` : p.text)).join("");
  expect(told('has(entry.year) ? "years(" : years(a)')).toBe('[word has](entry.year) ? [quote "years("] : [word years](a)');
  expect(told("years(entry.died, 1)", [wrong(12, 16)])).toBe("[word years](entry.[wrong died], 1)");
  expect(told("1 +", [wrong(3, 3)])).toBe("1 +[wrong   ]");
});
