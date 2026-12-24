import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import axe from "axe-core";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { asOf, updateEntry } from "./api";
import "./testing";
import Workspace from "./Workspace";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

type At = { calendar: string | null; entered: string };
const year = (n: number, calendar: string | null = null): At => ({ calendar, entered: `year ${n}` });
const viewOf = (at: At) => {
  const n = Number(/\d+/.exec(at.entered)![0]);
  return { at, words: `at the end of year ${n}`, short: `${n}`, before: { at: year(n - 1), short: `${n - 1}` }, after: { at: year(n + 1), short: `${n + 1}` } };
};
const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 14, created_at: "2026-12-21T00:00:00Z", archived: false };
const moment = (when: string, more = {}) => ({ when, end: "begins", unsure: false, unread: false, backwards: false, field: "", label: "", also: [], line: null, side: "", ...more });
const reads = ["list_categories", "list_entries", "get_entry", "list_archived", "folders", "folder_entries", "filter_filed", "relationships", "chronology", "explain_calculation"];
const whole = {
  id: "aldric", type_id: "noble", type_name: "Noble", name: "Aldric I", summary: "", body_md: "He ruled.", canon_status: "canon", canon_label: "Canon", attributes: "{}", dates_unread: [],
  dates_meta: JSON.stringify({ from: { entered: "year 961" }, to: { entered: "year 1020" } }), linked_from: [], links: [], archived_links: [], box_caption: "", sources: "", author_notes: "",
  archived: false, own_version: true, aliases: [], tags: [], calculated: [], attachments: [],
};
let then: { presence: string; words: string };
let saving: () => Promise<unknown>;
beforeEach(() => {
  localStorage.clear();
  localStorage.setItem("sws.contents", "hidden");
  then = { presence: "there", words: "" };
  saving = async () => ({ entry: whole, problems: [] });
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: { at?: At; text?: string; place?: { end: string } } = {}) => {
    const past = args.at;
    if (cmd === "view_date") {
      if (/circa/.test(args.at!.entered)) throw { kind: "Refused", message: "Choose one date, such as a year." };
      return viewOf(args.at!);
    }
    if (cmd === "view_date_of") return viewOf(year(args.place!.end === "to" ? 1020 : 961, "plain"));
    if (cmd === "update_entry") return saving();
    return {
      list_timelines: [{ id: "canon", name: "Canon", parent_id: null }], list_categories: [{ type_id: "noble", key: "noble", name: "Nobles", count: past ? 2 : 3, parent_type_id: null }],
      list_entries: [{ id: "aldric", name: "Aldric I", summary: "", aliases: [] }, { id: "maud", name: "Maud", summary: "", aliases: [], ...(past && { perhaps: true }) }],
      get_entry: past ? { ...whole, dates_meta: JSON.stringify({ from: { entered: "year 961" } }), then } : whole,
      look_at_date: { line: "The world at the end of year 1012", read: true, offers: [], anew: null, lasted: null },
      chronology: [moment("year 961"), moment("circa 1010", past && { perhaps: "Some time from year 1005 to year 1015" }), moment("year 1020", { end: "ends", ...(past && { later: true }) })],
      list_pictures: {}, relationship_types: [], relationships: [], list_canon_statuses: [{ key: "canon", label: "Canon" }], neighbourhood: { nodes: [], edges: [] },
      get_type: { id: "noble", key: "noble", name: "Noble", parent_type_id: null, schema_version: 1, fields: [], inherited: [], entry_count: 1, child_count: 0 },
    }[cmd];
  });
});
afterEach(cleanup);

const settle = (ms = 30) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));
const click = async (b: HTMLElement) => (b.focus(), fireEvent.click(b), await settle());
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const side = () => within(screen.getByRole("navigation", { name: "Encyclopedia" }));
const open = async () => {
  const shown = render(<Workspace universe={vael} onClose={() => {}} />);
  await settle();
  await click(side().getByRole("button", { name: /^Nobles/ }));
  await click(side().getByRole("button", { name: "Aldric I" }));
  return shown;
};
const lookAt = async (words: string) => {
  fireEvent.keyDown(window, { key: "Y", ctrlKey: true, shiftKey: true });
  fireEvent.change(screen.getByRole("textbox", { name: "Which date?" }), { target: { value: words } });
  fireEvent.submit(screen.getByRole("dialog"));
  await settle();
};
const band = () => screen.queryByRole("region", { name: "The date that is shown" });
/** The reads since `from`, with the date each was asked for. */
const asked = (from: number) => invoke.mock.calls.slice(from).filter(([cmd]) => reads.includes(cmd)).map(([, args]) => args.at?.entered);

test("a_date_shows_a_band_and_everything_is_read_as_of_it", async () => {
  await open();
  expect(asked(0).every((at) => at === undefined)).toBe(true);
  let from = invoke.mock.calls.length;
  await lookAt("year 1012");
  expect(band()!.textContent).toContain("The world at the end of year 1012");
  expect(document.querySelector(".workspace")!.className).toContain("past");
  expect(screen.getByRole("region", { name: "Aldric I, at the end of year 1012" })).toBeTruthy();
  expect(new Set(asked(from))).toEqual(new Set(["year 1012"]));
  expect(side().getByRole("button", { name: /^Maud/ }).textContent).toContain("perhaps");
  expect(screen.getByText("The article is one text for all of time.")).toBeTruthy();
  from = invoke.mock.calls.length;
  await click(within(band()!).getByRole("button", { name: "Year 1013" }));
  expect(new Set(asked(from))).toEqual(new Set(["year 1013"]));
  from = invoke.mock.calls.length;
  // Esc is no way out: it is pressed for too many other things.
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(band()).toBeTruthy();
  await click(button("Back to all of time"));
  expect(band()).toBeNull();
  expect(new Set(asked(from))).toEqual(new Set([undefined]));
});

test("what_is_no_date_is_refused_in_the_box", async () => {
  await open();
  await lookAt("circa 1012");
  expect(screen.getByRole("alert").textContent).toContain("Choose one date");
  expect(band()).toBeNull();
});

test("edit_goes_back_to_all_of_time_and_saves_nothing_of_the_cut_page", async () => {
  await open();
  await lookAt("year 1012");
  await click(button("Edit (leaves 1012)"));
  await waitFor(() => expect(button("Done")).toBeTruthy());
  expect(band()).toBeNull();
  // The end that was left out is there again.
  expect((screen.getByLabelText("To") as HTMLInputElement).value).toBe("year 1020");
  expect(invoke.mock.calls.some(([cmd]) => cmd === "update_entry")).toBe(false);
});

test("a_page_that_is_cut_is_never_saved", async () => {
  await open();
  await lookAt("year 1012");
  await expect(updateEntry("canon", "aldric", { dates_meta: "{}" })).rejects.toThrow("only be read");
  expect(asOf.now()).toBeTruthy();
});

test("with_something_unsaved_all_of_time_stays", async () => {
  await open();
  await click(button("Edit"));
  saving = async () => Promise.reject({ kind: "Refused", message: "No." });
  fireEvent.change(screen.getByLabelText("Summary"), { target: { value: "King" } });
  await lookAt("year 1012");
  expect(band()).toBeNull();
  expect(screen.getByText(/so all of time stays: Aldric I/)).toBeTruthy();
});

test("a_page_says_that_it_is_not_there_yet", async () => {
  then = { presence: "not_yet", words: "year 961" };
  await open();
  await lookAt("year 900");
  expect(screen.getByText("Not there yet. From year 961.")).toBeTruthy();
});

test("the_chronology_leaves_out_what_comes_later_until_asked", async () => {
  localStorage.setItem("sws.view", "facts");
  await open();
  const lines = () => [...screen.getByRole("region", { name: "Chronology" }).querySelectorAll("li")].map((l) => l.textContent!);
  expect(lines()).toHaveLength(3);
  await lookAt("year 1012");
  expect(lines()).toHaveLength(2);
  expect(lines()[1]).toContain("perhaps: some time from year 1005 to year 1015");
  expect(screen.getByText(/1 thing happens later/)).toBeTruthy();
  await click(button("Show them"));
  expect(lines()).toHaveLength(3);
});

test("a_dates_menu_leads_to_the_world_then", async () => {
  await open();
  fireEvent.contextMenu(document.querySelector('[data-picture="moment:date-to"]')!);
  await click(screen.getByRole("menuitem", { name: "See the world then" }));
  expect(band()!.textContent).toContain("year 1020");
  expect(asOf.now()!.at.calendar).toBe("plain");
});

test("a_types_page_and_closing_end_the_view", async () => {
  const shown = await open();
  await lookAt("year 1012");
  await click(side().getByRole("button", { name: "New kind of relationship" }));
  expect(band()).toBeNull();
  await lookAt("year 1012");
  expect(screen.getByRole("region", { name: "Overview, at the end of year 1012" })).toBeTruthy();
  expect(screen.getByText("2 entries there then.")).toBeTruthy();
  shown.unmount();
  expect(asOf.now()).toBeNull();
});

test("search_says_that_it_shows_all_of_time", async () => {
  await open();
  await lookAt("year 1012");
  fireEvent.keyDown(window, { key: "F", ctrlKey: true, shiftKey: true });
  expect(within(screen.getByRole("dialog")).getByText(/shows all of time/)).toBeTruthy();
});

test("the_page_at_a_date_has_no_accessibility_problems", async () => {
  await open();
  await lookAt("year 1012");
  const found = await axe.run(document.body, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
  expect(found.violations.map((v) => `${v.id}: ${v.nodes[0].html}`)).toEqual([]);
});
