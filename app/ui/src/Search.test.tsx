import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { deleteFolder, renameFolder } from "./api";
import Search from "./Search";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const hit = (id: string, name: string, more = {}) => ({ id, name, type_name: "People", canon_label: "Canon", alias: null, excerpt: "", ...more });
const field = (key: string, kind: string, more = {}) => ({ id: key, key, label: key, kind, required: false, indexed: true, min: null, max: null, pattern: null, options: [], target_type: null, ...more });
let answer: { hits: unknown[]; more: boolean };
let folders: { id: string; name: string; parent_id: string | null; count: number }[];
const folder = (id: string, name: string, parent_id: string | null = null) => ({ id, name, parent_id, count: 0 });
const onOpen = vi.fn(), onClose = vi.fn(), save = vi.fn(async () => {});

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  answer = { hits: [hit("a", "Ilse \uFDD0Vörn\uFDD1", { alias: "Owl", excerpt: "keeps \uFDD0lamps\uFDD1" }), hit("b", "Bram")], more: false };
  folders = [];
  invoke.mockImplementation(async (c: string) => {
    if (c === "folders") return { folders, unfiled: 0 };
    if (c === "search") return answer;
    if (c === "list_tags") return ["coast"];
    if (c === "list_canon_statuses") return [{ key: "canon", label: "Canon" }];
    if (c === "list_link_targets") return [{ id: "x", name: "Saltmarch", summary: "", aliases: [] }];
    if (c === "get_type") return { inherited: [{ from: "", field: field("rank", "enum", { options: [{ key: "k", label: "King" }] }) }], fields: [field("home", "reference"), field("motto", "text"), field("hidden", "text", { indexed: false })] };
  });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});
const settle = () => act(async () => void (await vi.advanceTimersByTimeAsync(200)));
const show = async () => {
  render(<Search timeline="canon" types={[{ type_id: "p", key: "p", name: "People", count: 2, parent_type_id: null }]} save={save} onOpen={onOpen} onClose={onClose} />);
  await settle();
  return screen.getByRole("combobox", { name: "Search everything" });
};
const searches = () => invoke.mock.calls.filter((c) => c[0] === "search").map((c) => c[1]);
const choose = async (label: string, value: string) => {
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
  await settle();
};

test("typing_searches_once_after_saving_and_marks_the_words", async () => {
  const input = await show();
  expect(document.activeElement).toBe(input);
  expect(searches()).toEqual([]);
  fireEvent.change(input, { target: { value: "v" } });
  fireEvent.change(input, { target: { value: "vorn" } });
  await settle();
  expect(save).toHaveBeenCalledTimes(1);
  expect(searches()).toEqual([{ timeline: "canon", query: { text: "vorn", type_id: null, tag: null, canon_status: null, field: null, folder: null } }]);
  expect([...document.querySelectorAll("mark")].map((m) => m.textContent)).toEqual(["Vörn", "lamps"]);
  expect(screen.getByText("also Owl")).toBeTruthy();
  expect(screen.getByRole("status").textContent).toContain("2 results");
});

test("arrows_and_enter_open_a_result_and_escape_closes", async () => {
  const input = await show();
  fireEvent.change(input, { target: { value: "x" } });
  await settle();
  fireEvent.keyDown(input, { key: "ArrowDown" });
  expect(within(screen.getByRole("listbox", { name: "Results" })).getAllByRole("option")[1].getAttribute("aria-selected")).toBe("true");
  fireEvent.keyDown(input, { key: "ArrowDown" });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(onOpen).toHaveBeenCalledWith({ id: "a", name: "Ilse Vörn" });
  fireEvent.keyDown(input, { key: "Escape" });
  expect(onClose).toHaveBeenCalledTimes(2);
});

test("an_entry_without_a_name_can_be_seen_and_opened", async () => {
  answer = { hits: [hit("n", "")], more: false };
  const plain = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (c: string) => (c === "list_link_targets" ? [{ id: "n", name: "", summary: "", aliases: [] }] : plain(c)));
  fireEvent.change(await show(), { target: { value: "x" } });
  await settle();
  fireEvent.click(screen.getByRole("option", { name: /^\(no name\)/ }));
  expect(onOpen).toHaveBeenCalledWith({ id: "n", name: "" });
  await choose("Type", "p");
  await choose("Field", "home");
  expect([...screen.getByLabelText<HTMLSelectElement>("home").options].map((o) => o.text)).toEqual(["Any value", "(no name)"]);
});

test("filters_work_without_words_and_fields_follow_the_type", async () => {
  await show();
  expect(screen.queryByLabelText("Field")).toBeNull();
  await choose("Tag", "coast");
  expect(searches().at(-1).query).toMatchObject({ text: "", tag: "coast" });
  await choose("Type", "p");
  expect([...screen.getByLabelText<HTMLSelectElement>("Field").options].map((o) => o.text)).toEqual(["Any field", "rank", "home", "motto"]);
  await choose("Field", "rank");
  await choose("rank", "k");
  expect(searches().at(-1).query.field).toEqual({ key: "rank", value: "k", exact: true });
  await choose("Field", "home");
  expect(searches().at(-1).query.field).toBeNull();
  await choose("home", "x");
  expect(searches().at(-1).query.field).toEqual({ key: "home", value: "x", exact: true });
  await choose("Field", "motto");
  await choose("motto", "über");
  expect(searches().at(-1).query.field).toEqual({ key: "motto", value: "über", exact: false });
  await choose("Type", "");
  expect(searches().at(-1).query).toMatchObject({ type_id: null, field: null });
});

test("no_results_more_results_and_errors_are_told", async () => {
  const input = await show();
  answer = { hits: [], more: false };
  fireEvent.change(input, { target: { value: "zz" } });
  await settle();
  expect(screen.getByRole("status").textContent).toContain("Nothing found");
  answer = { hits: [hit("a", "A")], more: true };
  fireEvent.change(input, { target: { value: "z" } });
  await settle();
  expect(screen.getByRole("status").textContent).toContain("The first 1 results");
  invoke.mockRejectedValue({ kind: "Db", message: "broken" });
  fireEvent.change(input, { target: { value: "y" } });
  await settle();
  expect(screen.getByRole("alert").textContent).toBe("broken");
});

test("enter_before_the_answer_opens_what_was_asked_not_what_is_shown", async () => {
  const input = await show();
  fireEvent.change(input, { target: { value: "salt" } });
  await settle();
  answer = { hits: [hit("w", "Salt Water")], more: false };
  fireEvent.change(input, { target: { value: "salt water" } });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(onOpen).not.toHaveBeenCalled();
  await settle();
  expect(onOpen).toHaveBeenCalledExactlyOnceWith({ id: "w", name: "Salt Water" });
});

test("searches_typed_over_while_one_runs_are_skipped", async () => {
  const input = await show();
  const plain = invoke.getMockImplementation()!;
  let finish = () => {};
  invoke.mockImplementation(async (c: string) => {
    if (c === "search" && searches().length === 1) await new Promise<void>((r) => (finish = r));
    return plain(c);
  });
  for (const value of ["a", "ab", "abc"]) {
    fireEvent.change(input, { target: { value } });
    await settle();
  }
  expect(searches()).toHaveLength(1);
  finish();
  await settle();
  expect(searches().map((s) => s.query.text)).toEqual(["a", "abc"]);
  expect(screen.getByRole("status").textContent).toContain("2 results");
});

test("an_error_takes_the_old_results_away_and_goes_when_nothing_is_asked", async () => {
  const input = await show();
  fireEvent.change(input, { target: { value: "a" } });
  await settle();
  const plain = invoke.getMockImplementation()!;
  invoke.mockRejectedValue({ kind: "Db", message: "broken" });
  fireEvent.change(input, { target: { value: "ab" } });
  await settle();
  expect(screen.getByRole("alert")).toBeTruthy();
  expect(document.querySelector(".search-hits li")).toBeNull();
  invoke.mockImplementation(plain);
  fireEvent.change(input, { target: { value: "" } });
  await settle();
  expect(screen.queryByRole("alert")).toBeNull();
});

test("a_folder_is_enough_to_search_and_same_names_are_told_apart", async () => {
  folders = [folder("k", "Keep", "n"), folder("n", "North"), folder("k2", "Keep", "s"), folder("s", "South")];
  const input = await show();
  const select = screen.getByLabelText<HTMLSelectElement>("Folder");
  expect([...select.options].map((o) => o.text)).toEqual(["Any folder", "North", "North / Keep", "South", "South / Keep", "In no folder"]);
  await choose("Folder", "k2");
  expect(searches().at(-1).query).toMatchObject({ text: "", folder: "k2" });
  expect(screen.getByRole("status").textContent).toContain("2 results");
  await choose("Folder", "none");
  expect(searches().at(-1).query.folder).toBe("");
  fireEvent.change(input, { target: { value: "owl" } });
  await choose("Folder", "n");
  expect(searches().at(-1).query).toMatchObject({ text: "owl", folder: "n" });
});

test("a_folder_renamed_or_deleted_meanwhile_leaves_no_broken_choice", async () => {
  folders = [folder("n", "North")];
  await show();
  await choose("Folder", "n");
  folders = [folder("n", "Far North")];
  await act(() => renameFolder("n", "Far North"));
  await settle();
  expect(screen.getByLabelText<HTMLSelectElement>("Folder").selectedOptions[0].text).toBe("Far North");
  folders = [folder("s", "South")];
  const asked = searches().length;
  await act(() => deleteFolder("n"));
  await settle();
  expect(screen.getByLabelText<HTMLSelectElement>("Folder").value).toBe("");
  expect(searches()).toHaveLength(asked);
  expect(screen.getByRole("status").textContent).not.toContain("results");
});

test("a_universe_without_folders_has_no_folder_filter", async () => {
  await show();
  expect(screen.queryByLabelText("Folder")).toBeNull();
});
