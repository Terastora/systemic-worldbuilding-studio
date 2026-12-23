import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import axe from "axe-core";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Moment, Related } from "./api";
import { blankKind } from "./readyKinds";
import "./testing";
import Workspace from "./Workspace";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 13, created_at: "2026-12-21T00:00:00Z", archived: false };
const born = { id: "b", key: "born", label: "Born", kind: "date", required: false, indexed: false, min: null, max: null, pattern: null, options: [], target_type: null };
const holding = { ...blankKind, id: "hold", key: "hold", name: "Holding", forward_label: "holds", inverse_label: "held by", used: 1 };
const tie = (id: string, name: string, more: Partial<Related> = {}): Related => ({
  id, kind: "hold", inverse: false, phrase: "held", other: { id: `e-${id}`, name, type_name: "Realm", archived: false }, from: "", to: "", from_lo: null, from_hi: null, to_lo: null, to_hi: null,
  strength: null, status: "", canon_status: "canon", source: "", notes: "", metadata: "{}", claimed_by: null, own_version: true, removed: false, problems: [], ...more,
});
const moment = (when: string, end: Moment["end"], more: Partial<Moment> = {}): Moment => ({ when, end, unsure: false, unread: false, backwards: false, field: "", label: "", also: [], line: null, side: "", ...more });
let told: Moment[];
let kinds: unknown[];
let entry: Record<string, unknown>;
beforeEach(() => {
  localStorage.clear();
  localStorage.setItem("sws.view", "facts");
  localStorage.setItem("sws.contents", "hidden");
  kinds = [holding];
  told = [
    moment("year 961", "begins", { also: [["born", "Born"]] }),
    moment("year 970", "at", { field: "born", label: "Born" }),
    moment("between year 987 and year 988", "begins", { unsure: true, line: tie("orren", "Orrenmark"), side: "The Crown" }),
    moment("year 990", "ends", { backwards: true, line: tie("vail", "Vail", { canon_status: "disputed", other: { id: "vail", name: "Vail", type_name: "Realm", archived: true } }) }),
    moment("soon", "ends", { unread: true }),
  ];
  entry = {
    id: "aldric", type_id: "noble", type_name: "Noble", name: "Aldric I", summary: "", body_md: "He ruled.", canon_status: "canon", canon_label: "Canon", dates_meta: "{}", attributes: "{}",
    linked_from: [], links: [], archived_links: [], box_caption: "", sources: "", author_notes: "", archived: false, own_version: true, aliases: [], tags: [], calculated: [], attachments: [],
  };
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: Record<string, unknown> = {}) => {
    if (cmd === "update_entry") return { entry: (entry = { ...entry, ...(args.patch as object) }), problems: [] };
    return {
      list_timelines: [{ id: "canon", name: "Canon", parent_id: null }], list_categories: [{ type_id: "noble", key: "noble", name: "Nobles", count: 1, parent_type_id: null }],
      list_entries: [{ id: "aldric", name: "Aldric I", summary: "", aliases: [] }], get_entry: entry, list_pictures: {}, relationship_types: kinds, calendar_year_days: 365,
      list_canon_statuses: [{ key: "canon", label: "Canon" }, { key: "disputed", label: "Disputed" }], relationships: [], chronology: told,
      get_type: { id: "noble", key: "noble", name: "Noble", parent_type_id: null, schema_version: 1, fields: [born], inherited: [], entry_count: 1, child_count: 0 },
    }[cmd];
  });
});
afterEach(cleanup);

const settle = (ms = 20) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));
const click = async (b: HTMLElement) => (b.focus(), fireEvent.click(b), await settle());
const open = async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await settle();
  const side = () => within(screen.getByRole("navigation", { name: "Encyclopedia" }));
  await click(side().getByRole("button", { name: /^Nobles/ }));
  await click(side().getByRole("button", { name: "Aldric I" }));
};
const part = () => screen.queryByRole("region", { name: "Chronology" });
const lines = () => [...part()!.querySelectorAll("li")];
const asked = () => invoke.mock.calls.filter((c) => c[0] === "chronology").length;
const labels = () => screen.getAllByRole("menuitem").map((i) => i.textContent!);

test("facts_tell_what_happened_in_the_order_of_the_core", async () => {
  await open();
  expect(lines().map((l) => l.textContent)).toEqual([
    "year 961Begins: Aldric I · Bornfrom this entry's dates",
    "year 970Bornfrom this entry's dates",
    "between year 987 and year 988Begins: held Orrenmark on the side “The Crown”Holding",
    `year 990Ends: held Vail Disputed ${"in the archive"}The start is after the end.Holding`,
    "soonEnds: Aldric IThis date can't be read, so it stands last.from this entry's dates",
  ]);
  expect(lines().map((l) => l.className)).toEqual(["", "", "unsure", "", "unread"]);
  // The article is for reading; an entry without dates has no empty heading.
  await click(screen.getByRole("button", { name: "Article" }));
  expect(part()).toBeNull();
  told = [];
  await click(screen.getByRole("button", { name: "Facts" }));
  expect(part()).toBeNull();
});

test("a_line_has_the_menu_of_its_relationship_and_a_date_leads_to_its_box", async () => {
  await open();
  fireEvent.contextMenu(within(lines()[2]).getByRole("button", { name: "Orrenmark" }));
  for (const label of ["Open Orrenmark", "Edit this relationship…", "Remove this relationship", "Edit the kind “Holding”"]) expect(labels().some((l) => l.includes(label)), label).toBe(true);
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  await settle();
  fireEvent.contextMenu(lines()[1].querySelector("b")!);
  await click(screen.getByRole("menuitem", { name: /Edit this date/ }));
  expect(document.activeElement).toBe(document.getElementById("field-born-from"));
  // One date that stands in two boxes leads to either.
  fireEvent.contextMenu(lines()[0].querySelector("b")!);
  await click(screen.getByRole("menuitem", { name: /Edit “Born”/ }));
  expect(document.activeElement).toBe(document.getElementById("field-born-from"));
  fireEvent.contextMenu(lines()[0].querySelector("b")!);
  await click(screen.getByRole("menuitem", { name: /Edit this date/ }));
  expect(document.activeElement).toBe(document.getElementById("date-from"));
  fireEvent.contextMenu(lines()[4].querySelector("b")!);
  await click(screen.getByRole("menuitem", { name: /Edit this date/ }));
  expect(document.activeElement).toBe(document.getElementById("date-to"));
});

test("the_kind_is_named_only_where_the_sentence_does_not_say_it", async () => {
  const of = (name: string, forward_label: string, inverse_label: string, phrase: string) => ({ name, forward_label, inverse_label, phrase });
  const cases: [ReturnType<typeof of>, string][] = [
    [of("holds", "holds", "held by", "held by"), ""],
    [of("Rule", "rules", "is ruled by", "was ruled by"), ""],
    [of("Marriage", "is married to", "is married to", "was married to"), ""],
    [of("Alliance", "is allied with", "is allied with", "is allied with"), ""],
    [of("War", "is at war with", "is at war with", "is at war with"), ""],
    [of("Holding", "holds", "held by", "held by"), "Holding"],
    [of("Heir", "is the heir of", "will be succeeded by", "was succeeded by"), "Heir"],
    [of("War", "warned", "was warned by", "warned"), "War"],
    [of("Ära", "prägte", "geprägt von", "prägte"), "Ära"],
  ];
  kinds = cases.map(([k], i) => ({ ...blankKind, ...k, id: `k${i}` }));
  told = cases.map(([k], i) => moment("year 1", "begins", { line: tie(`t${i}`, "X", { kind: `k${i}`, phrase: k.phrase }) }));
  await open();
  expect(lines().map((l) => l.querySelector(".chron-from")!.textContent)).toEqual(cases.map(([, said]) => said));
});

test("it_is_told_anew_after_a_save", async () => {
  await open();
  await click(screen.getByRole("button", { name: "Edit" }));
  const before = asked();
  const box = document.getElementById("date-from")!;
  fireEvent.change(box, { target: { value: "year 962" } });
  told = [moment("year 962", "begins")];
  fireEvent.blur(box);
  await settle(1200);
  expect(asked()).toBeGreaterThan(before);
  expect(lines()).toHaveLength(1);
});

test("a_long_life_shows_a_dozen_first", async () => {
  told = Array.from({ length: 200 }, (_, i) => moment(`year ${i}`, "begins", { line: tie(`t${i}`, `Realm ${i}`) }));
  await open();
  expect(lines()).toHaveLength(12);
  await click(within(part()!).getByRole("button", { name: "Show all 200" }));
  await settle(40);
  expect(lines()).toHaveLength(200);
  expect(document.activeElement!.textContent).toBe("Realm 12");
});

test("a_screen_reader_can_use_it_and_a_failure_is_said", async () => {
  await open();
  const found = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
  expect(found.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html).join(" | ")}`)).toEqual([]);
  cleanup();
  const usual = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: Record<string, unknown>) => (cmd === "chronology" ? Promise.reject({ kind: "Io", message: "No disk" }) : usual(cmd, args)));
  await open();
  expect(within(part()!).getByRole("alert").textContent).toBe("No disk");
});
