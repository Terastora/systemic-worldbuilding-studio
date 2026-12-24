import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Entry } from "./api";
import { useEntryEditor } from "./EntryEditor";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));

const PARTS = ["summary", "sources", "author_notes", "body_md", "box_caption", "dates_meta", "attributes"] as const;
type Part = (typeof PARTS)[number];
const blank = (id: string) => ({
  id, type_id: "t", type_name: "T", name: id.toUpperCase(), summary: "", body_md: "", canon_status: "canon", canon_label: "Canon", dates_meta: "{}", dates_unread: [], attributes: "{}", linked_from: [], links: [],
  archived_links: [], box_caption: "", sources: "", author_notes: "", archived: false, own_version: true, aliases: [], tags: [], calculated: [], attachments: [],
}) as Entry;
/** What the core has stored, by entry. */
let stored: Record<string, Entry>;
/** What the core says to a save, and after how long. */
let answer: (patch: Partial<Entry>) => [kind: "ok" | "Db" | "Invalid", ms: number];
beforeEach(() => {
  vi.useFakeTimers();
  stored = { a: blank("a"), b: blank("b") };
  invoke.mockReset();
  invoke.mockImplementation((cmd: string, args: { id: string; patch: Partial<Entry> }) => {
    if (cmd !== "update_entry") return Promise.resolve(undefined);
    const [kind, ms] = answer(args.patch);
    return new Promise((resolve, reject) =>
      setTimeout(() => {
        if (kind !== "ok") return reject({ kind, message: kind });
        stored[args.id] = { ...stored[args.id], ...args.patch };
        resolve({ entry: stored[args.id], problems: [] });
      }, ms),
    );
  });
});
afterEach(() => (cleanup(), vi.useRealTimers()));

const start = () => {
  const said: string[] = [];
  const hook = renderHook(({ entry }) => useEntryEditor(entry, "canon", () => {}, (words) => said.push(words)), { initialProps: { entry: stored.a } });
  const ed = () => hook.result.current;
  return { ed, said, open: (id: string) => hook.rerender({ entry: stored[id] }), type: (part: Part, text: string) => act(() => ed().change({ [part]: text }, { [part]: text })) };
};
const pass = (ms: number) => act(async () => void (await vi.advanceTimersByTimeAsync(ms)));
/** The same numbers every time (mulberry32). */
const dice = (seed: number) => () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};

test("whatever_the_core_answers_what_was_typed_last_is_stored_and_shown", async () => {
  for (let seed = 1; seed <= 250; seed++) {
    stored = { a: blank("a"), b: blank("b") };
    const roll = dice(seed);
    const one = <X,>(list: readonly X[]) => list[Math.floor(roll() * list.length)];
    const bad = new Set<string>();
    answer = (patch) => [Object.keys(patch).some((k) => bad.has(k)) ? "Invalid" : roll() < 0.3 ? "Db" : roll() < 0.1 ? "Invalid" : "ok", Math.floor(roll() * 400)];
    const { ed, open, type } = start();
    const typed: Record<string, Partial<Entry>> = { a: {}, b: {} };
    let here = "a";
    const steps: string[] = [];
    const matches = (when: string) => {
      const why = `seed ${seed}, ${when}: ${steps.join(", ")}`;
      expect(ed().draft, why).toMatchObject(typed[here]);
      if (!ed().unsaved()) expect(stored[here], why).toMatchObject(typed[here]);
    };
    for (let i = 0; i < 25; i++) {
      const what = roll();
      if (what < 0.55) {
        const part = one(PARTS);
        typed[here][part] = `${part} ${i}`;
        type(part, `${part} ${i}`);
        steps.push(`${part} ${i}`);
      } else if (what < 0.65) {
        const part = one(PARTS);
        if (!bad.delete(part)) bad.add(part);
        steps.push(`turn ${part}`);
      } else if (what < 0.72) {
        here = here === "a" ? "b" : "a";
        open(here);
        steps.push(`open ${here}`);
      } else if (what < 0.8) {
        act(() => void ed().flush());
        steps.push("leave the box");
      } else {
        const ms = one([10, 150, 600, 3500]);
        await pass(ms);
        steps.push(`wait ${ms}`);
      }
      matches(`step ${i}`);
    }
    // The core is well again; the next change brings along what was refused.
    answer = () => ["ok", 5];
    for (const id of ["a", "b", "a"]) {
      await pass(10000);
      open((here = id));
      typed[id].summary = `end ${id}`;
      type("summary", `end ${id}`);
    }
    await pass(10000);
    matches("end");
    expect([ed().unsaved(), ed().unsavedAnywhere(), ed().saveError], `seed ${seed}`).toEqual([false, false, null]);
    expect(stored, `seed ${seed}: ${steps.join(", ")}`).toMatchObject(typed);
    cleanup();
  }
});

test("refused_words_are_tried_again_on_leaving_and_wait_for_the_author_with_the_entrys_name", async () => {
  let bad = true;
  answer = (patch) => ["author_notes" in patch && bad ? "Invalid" : "ok", 5];
  const { ed, open, said, type } = start();
  type("author_notes", "Hush");
  await pass(1000);
  expect([ed().saveError, said]).toEqual(["Invalid", []]);
  open("b");
  await pass(1000);
  expect(said).toEqual(["Not saved in A: Author's notes. Open it to see why."]);
  // The other page has nothing to do with it, and its saves don't end it.
  expect([ed().saveError, ed().unsaved(), ed().unsavedAnywhere()]).toEqual([null, false, true]);
  type("summary", "B");
  await pass(1000);
  expect([ed().saveError, ed().unsavedAnywhere(), stored.b.author_notes]).toEqual([null, true, ""]);
  open("a");
  expect([ed().draft!.author_notes, ed().saveError]).toEqual(["Hush", "Invalid"]);
  bad = false;
  open("b");
  await pass(1000);
  expect([stored.a.author_notes, ed().unsavedAnywhere(), said.length]).toEqual(["Hush", false, 1]);
});

test("a_refusal_that_comes_when_another_page_is_open_names_its_own", async () => {
  answer = (patch) => ["sources" in patch ? "Invalid" : "ok", 300];
  const { ed, open, said, type } = start();
  type("sources", "A roll");
  open("b");
  await pass(1000);
  expect([ed().saveError, said]).toEqual([null, ["Not saved in A: Sources. Open it to see why."]]);
  open("a");
  expect([ed().draft!.sources, ed().saveError]).toEqual(["A roll", "Invalid"]);
});

test("a_refused_change_to_a_relationship_waits_on_its_own_page_too", async () => {
  const usual = invoke.getMockImplementation()!;
  let bad = true;
  invoke.mockImplementation((cmd: string, args: { id: string; patch: Partial<Entry> }) => (cmd !== "update_relationship" ? usual(cmd, args) : bad ? Promise.reject({ kind: "Invalid", message: "No" }) : Promise.resolve()));
  const { ed, open, said } = start();
  act(() => ed().changeRelationship("tie", { notes: "Hush" }));
  await pass(1000);
  expect([ed().refusal("tie"), ed().saveError, said]).toEqual(["No", "No", []]);
  open("b");
  await pass(1000);
  expect([ed().saveError, ed().unsaved(), ed().unsavedAnywhere(), said]).toEqual([null, false, true, ["Not saved in A: Relationships. Open it to see why."]]);
  open("a");
  expect([ed().saveError, ed().typed("tie")]).toEqual(["No", { notes: "Hush" }]);
  bad = false;
  act(() => ed().changeRelationship("tie", { from: "year 1" }));
  await pass(1000);
  expect([ed().saveError, ed().unsavedAnywhere()]).toEqual([null, false]);
});

test("a_deleted_entry_has_no_refused_words_left", async () => {
  answer = () => ["Invalid", 5];
  const { ed, open, said, type } = start();
  type("sources", "A roll");
  await pass(1000);
  act(() => ed().forgetEntry("a"));
  open("b");
  await pass(1000);
  expect([ed().unsavedAnywhere(), said]).toEqual([false, []]);
});

test("how_a_date_was_understood_is_shown_also_while_something_else_stays_refused", async () => {
  answer = (patch) => ["summary" in patch ? "Invalid" : "ok", 10];
  const { ed, type } = start();
  type("summary", "refused");
  await pass(1000);
  // What the core will say of the date that comes next.
  stored.a = { ...stored.a, dates_unread: ["to"] };
  type("dates_meta", '{"to":{"entered":"sometime"}}');
  await pass(1000);
  expect(ed().draft).toMatchObject({ summary: "refused", dates_meta: '{"to":{"entered":"sometime"}}', dates_unread: ["to"] });
});
