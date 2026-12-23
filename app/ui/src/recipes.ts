import type { Calculation } from "./bindings/Calculation";
import type { Offer } from "./bindings/Offer";
import { T } from "./texts";

/** The ready-made calculations. A blank is a whole piece of the calculation, so that the core can put new keys into it. */
export type Recipe = "between" | "inYear" | "reckon" | "count" | "take" | "either";
export const RECIPES: Recipe[] = ["between", "inYear", "reckon", "count", "take", "either"];

export const COMPARED = ["<", "<=", "==", "!=", ">=", ">"];
export const quoted = (text: string) => `"${text.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`;
/** What stands in quotes, or null if it isn't one text. */
export const unquoted = (piece: string) => (/^"(?:[^"\\]|\\.)*"$/.test(piece) ? piece.slice(1, -1).replace(/\\(.)/g, "$1") : null);
export const isNumber = (piece: string) => /^-?\d+(\.\d+)?$/.test(piece);

/** The text of a recipe with its blanks filled, or "" while one is empty. */
export function build(recipe: string, b: string[]): string {
  if (b.some((piece) => !piece)) return "";
  switch (recipe) {
    case "between":
      return `${b[0]}(${b[1]}, ${b[2]})`;
    case "inYear":
      return `years(${b[0]}, inYear(${b[1]}))`;
    case "reckon":
      return `${b[0]} ${b[1]} ${b[2]}`;
    case "count":
      return `count(${b[1]})`;
    case "take":
      return b[1];
    case "either":
      return `${b[1]} ? ${b[2]} : ${b[3]}`;
    default:
      return "";
  }
}

/** The recipe a calculation was made with, if it still gives exactly its text; otherwise it was written by hand. */
export const chosenOf = (c: Calculation | undefined) => (c?.chosen && build(c.chosen.recipe, c.chosen.blanks) === c.expression ? c.chosen : undefined);

export const make = (recipe: Recipe, blanks: string[]): Calculation => ({ expression: build(recipe, blanks), chosen: { recipe, blanks } });

export const ofSort = (offers: Offer[], ...sorts: string[]) => offers.filter((o) => sorts.includes(o.sort));
/** One value, not a linked entry or a list. */
export const single = (o: Offer) => !["entry", "list"].includes(o.sort);

/** A condition to begin with. */
export function firstCondition(o: Offer): string {
  if (o.sort === "number") return `${o.text} < 10`;
  if (o.sort === "yes_no") return o.text;
  if (o.sort === "choice" && o.options[0]) return `${o.text} == ${quoted(o.options[0].key)}`;
  return `has(${o.text})`;
}
/** Conditions for the things of a list, each a text with `x`. */
export const conditions = (o: Offer): { label: string; option?: string; text: string }[] =>
  o.within.flatMap((w) =>
    w.sort === "yes_no" ? [{ label: w.label, text: `x${w.text}` }] : w.sort === "choice" ? w.options.map((c) => ({ label: w.label, option: c.label, text: `x${w.text} == ${quoted(c.key)}` })) : [],
  );

/** A recipe with its blanks filled as well as the fields allow; "" where nothing fits. */
export function first(recipe: Recipe, offers: Offer[]): string[] {
  const text = (o: Offer | undefined) => o?.text ?? "";
  const dates = ofSort(offers, "date");
  const numbers = ofSort(offers, "number");
  switch (recipe) {
    case "between":
      return ["years", text(dates[0]), text(dates[1] ?? dates[0])];
    case "inYear":
      return [text(dates[0]), "1100"];
    case "reckon":
      return [text(numbers[0]), "+", numbers[1]?.text ?? "1"];
    case "count": {
      const list = text(ofSort(offers, "list")[0]);
      return [list, list];
    }
    case "take": {
      const link = ofSort(offers, "entry")[0];
      const inner = link?.within.find((o) => single(o) && !o.text.startsWith("._")) ?? link?.within.find(single);
      return [text(link), inner ? link.text + inner.text : ""];
    }
    case "either": {
      const all = offers.filter(single);
      const about = numbers[0] ?? all.find((o) => !o.text.startsWith("entry._")) ?? all[0];
      return [text(about), about ? firstCondition(about) : "", quoted(T.common.yes), quoted(T.common.no)];
    }
  }
}

/** The sign and the value of `entry.age < 16`, for the lists it is shown in. */
export function compared(about: string, condition: string): { sign: string; value: string } {
  const rest = condition.startsWith(`${about} `) ? condition.slice(about.length + 1) : "";
  const at = rest.indexOf(" ");
  return { sign: rest.slice(0, at), value: rest.slice(at + 1) };
}

/**
 * A key was changed in the editor and isn't saved: a calculation that isn't either gets it here. The saved ones get
 * theirs from the core, which knows them by position.
 */
export function rekeyed(c: Calculation, from: string, to: string): Calculation {
  const word = (key: string) => (["in", "true", "false", "null"].includes(key) ? `entry["${key}"]` : `entry.${key}`);
  const old = new RegExp(`\\bentry(?:\\.${from}(?!\\w)|\\["${from}"\\])`, "g");
  const swap = (text: string) => text.replace(old, () => word(to));
  return { expression: swap(c.expression), ...(c.chosen ? { chosen: { ...c.chosen, blanks: c.chosen.blanks.map(swap) } } : {}) };
}
