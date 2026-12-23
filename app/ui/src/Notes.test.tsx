import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import axe from "axe-core";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import "./testing";
import Workspace from "./Workspace";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 13, created_at: "2026-12-21T00:00:00Z", archived: false };
const NOTES = "He killed Osric.\n\nTell nobody.";
let entry: Record<string, unknown>;
let refuse: unknown;
beforeEach(() => {
  localStorage.clear();
  localStorage.setItem("sws.contents", "hidden");
  refuse = null;
  entry = {
    id: "aldric", type_id: "noble", type_name: "Noble", name: "Aldric I", summary: "", body_md: "He ruled.", canon_status: "canon", canon_label: "Canon", dates_meta: "{}", attributes: "{}",
    linked_from: [], links: [], archived_links: [], box_caption: "", sources: "The Roll of Orrenkeep\n\n A song ", author_notes: NOTES, archived: false, own_version: true, aliases: [], tags: [], calculated: [], attachments: [],
  };
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: Record<string, unknown> = {}) => {
    if (cmd === "update_entry") {
      if (refuse) throw refuse;
      return { entry: (entry = { ...entry, ...(args.patch as object) }), problems: [] };
    }
    return {
      list_timelines: [{ id: "canon", name: "Canon", parent_id: null }], list_categories: [{ type_id: "noble", key: "noble", name: "Nobles", count: 1, parent_type_id: null }],
      list_entries: [{ id: "aldric", name: "Aldric I", summary: "", aliases: [] }, { id: "maud", name: "Maud", summary: "", aliases: [] }],
      get_entry: args.id === "maud" ? { ...entry, id: "maud", name: "Maud", sources: "", author_notes: "" } : entry,
      list_pictures: {}, relationship_types: [], calendar_year_days: 365, list_canon_statuses: [{ key: "canon", label: "Canon" }], relationships: [], chronology: [],
      get_type: { id: "noble", key: "noble", name: "Noble", parent_type_id: null, schema_version: 1, fields: [], inherited: [], entry_count: 1, child_count: 0 },
    }[cmd];
  });
});
afterEach(cleanup);

const settle = (ms = 20) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));
const click = async (b: HTMLElement) => (b.focus(), fireEvent.click(b), await settle());
const side = () => within(screen.getByRole("navigation", { name: "Encyclopedia" }));
const open = async (name = "Aldric I") => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await settle();
  await click(side().getByRole("button", { name: /^Nobles/ }));
  await click(side().getByRole("button", { name }));
};
const part = (name: string) => screen.queryByRole("region", { name });
const box = (name: string) => screen.getByRole("textbox", { name }) as HTMLTextAreaElement;
const patches = () => invoke.mock.calls.filter((c) => c[0] === "update_entry").map((c) => c[1]);
const labels = () => screen.getAllByRole("menuitem").map((i) => i.textContent!.trim());
const choose = async (label: string) => click(screen.getByRole("menuitem", { name: new RegExp(`^\\s*${label}`) }));

test("the_article_ends_with_its_sources_and_the_private_notes_and_the_facts_have_neither", async () => {
  await open();
  expect([...part("Sources")!.querySelectorAll("li")].map((l) => l.textContent!.trim())).toEqual(["The Roll of Orrenkeep", "A song"]);
  expect(part("Author's notes")!.querySelector("p")!.textContent).toBe(NOTES);
  expect(part("Author's notes")!.textContent).toContain("For you alone: not part of the article, nor of your entries as files.");
  // The notes come after everything that is for readers.
  const parts = [...document.querySelectorAll(".entry-text > section")];
  expect(parts.at(-1)).toBe(part("Author's notes"));
  await click(screen.getByRole("button", { name: "Facts" }));
  expect([part("Sources"), part("Author's notes")]).toEqual([null, null]);
});

test("empty_parts_are_drawn_only_while_editing_and_reached_from_the_menu", async () => {
  await open("Maud");
  expect([part("Sources"), part("Author's notes")]).toEqual([null, null]);
  await click(screen.getByRole("button", { name: "Facts" }));
  fireEvent.contextMenu(screen.getByRole("heading", { level: 1 }));
  expect(labels()).toContain("Add sources…");
  await choose("Write author's notes…");
  expect(document.activeElement).toBe(box("Author's notes"));
  expect(box("Sources").value).toBe("");
});

test("what_is_typed_is_saved_as_typed_also_when_the_page_is_left_at_once", async () => {
  await open();
  await click(screen.getByRole("button", { name: "Edit" }));
  fireEvent.change(box("Sources"), { target: { value: "A letter\n" } });
  expect(box("Sources").value).toBe("A letter\n");
  fireEvent.change(box("Author's notes"), { target: { value: " Plan: " } });
  // Another view, then another entry, before the pause that saves.
  await click(screen.getByRole("button", { name: "Facts" }));
  await click(side().getByRole("button", { name: "Maud" }));
  await settle(50);
  expect(patches()).toEqual([{ timeline: "canon", id: "aldric", patch: { sources: "A letter\n", author_notes: " Plan: " } }]);
});

test("a_save_that_fails_keeps_the_notes_on_the_page_and_says_so", async () => {
  await open();
  await click(screen.getByRole("button", { name: "Edit" }));
  refuse = { kind: "Invalid", message: "No" };
  fireEvent.change(box("Author's notes"), { target: { value: "Kept" } });
  fireEvent.blur(box("Author's notes"));
  await settle(50);
  expect(box("Author's notes").value).toBe("Kept");
  expect(screen.getByText(/Couldn't save: No/)).toBeTruthy();
});

test("each_part_has_a_full_menu", async () => {
  const written = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", { value: { writeText: written }, configurable: true });
  await open();
  fireEvent.contextMenu(part("Sources")!.querySelectorAll("li")[1]);
  expect(labels().slice(0, 2)).toEqual(["Edit the sources", "Copy this source"]);
  expect(labels().filter((l) => l === "Edit the sources")).toHaveLength(1);
  for (const label of ["Edit the author's notes", "All commands", "History"]) expect(labels().some((l) => l.startsWith(label)), label).toBe(true);
  await choose("Copy this source");
  expect(written).toHaveBeenLastCalledWith("A song");
  fireEvent.contextMenu(part("Author's notes")!.querySelector("p")!);
  await choose("Copy the author's notes");
  expect(written).toHaveBeenLastCalledWith(NOTES);
  fireEvent.contextMenu(part("Author's notes")!.querySelector("p")!);
  await choose("Edit the author's notes");
  expect(document.activeElement).toBe(box("Author's notes"));
});

test("an_archived_entry_shows_them_and_offers_no_change", async () => {
  entry.archived = true;
  await open();
  fireEvent.contextMenu(part("Author's notes")!.querySelector("p")!);
  expect(labels()[0]).toBe("Copy the author's notes");
  expect(labels().filter((l) => /^(Edit|Write|Add)/.test(l))).toEqual([]);
});

test("the_checker_finds_nothing_in_reading_or_writing", async () => {
  await open();
  const wrong = async () => (await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } })).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html).join(" | ")}`);
  expect(await wrong()).toEqual([]);
  await click(screen.getByRole("button", { name: "Edit" }));
  expect(await wrong()).toEqual([]);
});
