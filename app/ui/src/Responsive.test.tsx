import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { openPages } from "./testing";
import Workspace from "./Workspace";

// The window's size (#14). The test browser has no layout, so only what the code does at a width is seen here.
const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 6, created_at: "2026-12-21T00:00:00Z", archived: false };
const ilse = { id: "ilse", type_id: "person", type_name: "People", name: "Ilse Varn", summary: "", calculated: [], body_md: "Text.", canon_status: "canon", canon_label: "Canon", attributes: "{}", dates_meta: "{}", dates_unread: [], linked_from: [], archived_links: [], box_caption: "", sources: "", author_notes: "", links: [], archived: false, own_version: true, aliases: [], tags: ["coast"] };
let width = 1280;
const watching = new Set<() => void>();
const resize = (to: number) => act(async () => ((width = to), watching.forEach((changed) => changed())));
beforeEach(() => {
  localStorage.clear();
  window.matchMedia = ((query: string) => ({ get matches() { return width <= Number(/max-width: (\d+)px/.exec(query)?.[1] ?? -1); }, addEventListener: (_: string, f: () => void) => watching.add(f), removeEventListener: (_: string, f: () => void) => watching.delete(f) })) as unknown as typeof window.matchMedia;
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string) =>
    ({ list_timelines: [{ id: "canon", name: "Canon", parent_id: null }], list_categories: [{ type_id: "person", key: "person", name: "People", count: 1 }], list_entries: [ilse], get_entry: ilse, list_pictures: {}, calendar_year_days: 365 })[cmd],
  );
});
afterEach(() => {
  cleanup();
  width = 1280;
  Reflect.deleteProperty(window, "matchMedia");
});

const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 20))));
const sidebar = () => screen.getByRole("navigation", { name: "Encyclopedia" });
const workspace = () => document.querySelector(".workspace")!;
const menuButton = () => screen.getByRole("button", { name: "Sidebar" });
const openIlse = async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await settle();
  if (width < 760) fireEvent.click(menuButton());
  fireEvent.click(within(sidebar()).getByRole("button", { name: /^People/ }));
  await settle();
  fireEvent.click(within(sidebar()).getByRole("button", { name: "Ilse Varn" }));
  await settle();
};

test("wide_windows_have_the_details_beside_the_page", async () => {
  await openIlse();
  expect(screen.getByRole("complementary", { name: "Details" }).closest(".page")).toBeNull();
  expect(screen.queryByRole("button", { name: "Sidebar" })).toBeNull();
});

test("narrow_windows_have_the_details_under_the_article_and_can_still_hide_them", async () => {
  width = 900;
  await openIlse();
  expect(screen.getByRole("complementary", { name: "Details" }).closest(".page")).toBeTruthy();
  expect(workspace().classList.contains("no-details")).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Hide details panel" }));
  expect(screen.queryByRole("complementary", { name: "Details" })).toBeNull();
});

test("the_narrowest_windows_keep_the_sidebar_in_a_drawer", async () => {
  width = 500;
  await openIlse();
  // Choosing closes it, and the page gets the focus.
  expect(workspace().classList.contains("drawer")).toBe(false);
  expect(document.activeElement).toBe(document.querySelector(".page"));
  expect(within(openPages()).getByRole("button", { name: "Ilse Varn", current: "page" })).toBeTruthy();
  fireEvent.click(menuButton());
  expect(menuButton().getAttribute("aria-expanded")).toBe("true");
  expect(sidebar().contains(document.activeElement)).toBe(true);
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  expect(workspace().classList.contains("drawer")).toBe(false);
  expect(document.activeElement).toBe(menuButton());
  fireEvent.click(menuButton());
  fireEvent.click(document.querySelector(".scrim-drawer")!);
  expect(workspace().classList.contains("drawer")).toBe(false);
});

test("new_type_from_a_menu_in_a_narrow_window_lands_in_the_name_box", async () => {
  width = 500;
  await openIlse();
  fireEvent.contextMenu(document.querySelector(".page")!);
  fireEvent.click(screen.getByRole("menuitem", { name: "New type" }));
  await settle();
  expect(workspace().classList.contains("drawer")).toBe(true);
  expect(document.activeElement).toBe(within(sidebar()).getByLabelText("New type name"));
});

test("widening_the_window_shuts_the_drawer_for_good", async () => {
  width = 500;
  await openIlse();
  fireEvent.click(menuButton());
  await resize(900);
  await resize(500);
  expect(workspace().classList.contains("drawer")).toBe(false);
});

test("half_typed_words_and_the_focus_stay_when_the_details_move", async () => {
  await openIlse();
  fireEvent.click(screen.getByRole("button", { name: "Edit" }));
  const tag = () => screen.getByLabelText<HTMLInputElement>("Add tag");
  tag().focus();
  fireEvent.change(tag(), { target: { value: "harb" } });
  for (const to of [900, 1280]) {
    await resize(to);
    expect(tag().value).toBe("harb");
    expect(document.activeElement).toBe(tag());
    expect(!!tag().closest(".page")).toBe(to < 1000);
  }
});
