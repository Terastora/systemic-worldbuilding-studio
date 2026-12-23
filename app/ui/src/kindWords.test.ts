import { expect, test } from "vitest";
import { nameOf, otherWay, pastOf } from "./kindWords";
import { blankKind, readyFor, readyKinds } from "./readyKinds";

const all = readyKinds.flatMap((g) => g.kinds);

test.each([
  ["is the parent of", "is the child of"], ["child of", "is the parent of"], ["rules", "is ruled by"], ["hates", "is hated by"], ["steals", "is stolen by"], ["robs", "is robbed by"], ["carries", "is carried by"],
  ["owes a favour to", "is owed a favour by"], ["is the friend of", "is the friend of"], ["liege of", "vassal of"], ["is a guardian of", "is the ward of"], ["is the squire of", "has as squire"], ["is a priest of", "has as a priest"],
  ["is in love with", "is in love with"], ["dreams about", ""], ["", ""], ["is", ""], ["kiss", ""],
])("the other way round of “%s” is “%s”", (words, other) => expect(otherWay(words)).toBe(other));

test.each([
  ["is the parent of", "was the parent of"], ["rules", "ruled"], ["knows the secret of", "knew the secret of"], ["plans", "planned"], ["borders", "bordered"], ["betrays", "betrayed"], ["watches", "watched"], ["carries", "carried"],
  ["ruled by", "was ruled by"], ["liege of", "was liege of"], ["founded", ""], ["", ""],
])("“%s” ends as “%s”", (words, past) => expect(pastOf(words)).toBe(past));

test.each([["is the parent of", "Parent"], ["owes a debt to", "Owes a debt"], ["lies in", "Lies in"], ["is at war with", "At war"], ["rules", "Rules"], ["is", "Is"], ["", ""]])("“%s” is named “%s”", (words, name) => expect(nameOf(words)).toBe(name));

test("ready_made_kinds_are_whole_and_read_differently", () => {
  const words = all.flatMap((k) => (k.directed ? [k.forward_label, k.inverse_label] : [k.forward_label]));
  expect(new Set(words).size).toBe(words.length);
  for (const k of all) {
    expect(k.name && k.forward_label && k.inverse_label).toBeTruthy();
    // The core refuses it.
    expect(k.directed || !k.acyclic, k.name).toBe(true);
    // The guess knows the past forms written there.
    for (const side of ["forward", "inverse"] as const) if (k.wording[`${side}_past`]) expect(pastOf(k[`${side}_label`]), k.name).toBe(k.wording[`${side}_past`]);
  }
});

test("what_the_universe_has_already_is_left_out_whichever_way_it_was_written", () => {
  const left = readyFor([{ ...blankKind, forward_label: "Child of", inverse_label: "progenitor of" }, { ...blankKind, forward_label: "ruled by", inverse_label: "x" }]).flatMap((g) => g.kinds.map((k) => k.name));
  expect(left).not.toContain("Parent");
  expect(left).not.toContain("Rule");
  expect(left).toContain("Marriage");
  expect(readyFor(all)).toEqual([]);
});
