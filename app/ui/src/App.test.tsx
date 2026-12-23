import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "./App";
import type { CoreEvent } from "./bindings/CoreEvent";
import type { UniverseInfo } from "./bindings/UniverseInfo";
import type { UniverseSummary } from "./bindings/UniverseSummary";

const invoke = vi.fn();
let coreListeners: ((e: { payload: CoreEvent }) => void)[] = [];
let closeListener: (() => void) | undefined;

vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, cb: (e: { payload: CoreEvent }) => void) => {
    if (name === "core-event") coreListeners.push(cb);
    else closeListener = cb as () => void;
    return Promise.resolve(() => {});
  },
}));

const info = (name: string, archived = false): UniverseInfo => ({
  id: `id-${name}`,
  name,
  path: `F:/Worlds/${name}`,
  schema_version: 2,
  created_at: "2026-12-21T00:00:00Z",
  archived,
});
const row = (i: UniverseInfo): UniverseSummary => ({ path: i.path, last_opened: "2026-12-22T10:00:00Z", info: i, problem: null });
const gone: UniverseSummary = { path: "F:/Worlds/Gone", last_opened: "2026-12-20T10:00:00Z", info: null, problem: "F:/Worlds/Gone is not a universe" };

let listed: UniverseSummary[] = [];
beforeEach(() => {
  coreListeners = [];
  listed = [row(info("Vael")), gone];
  invoke.mockReset();
  invoke.mockImplementation((cmd: string) =>
    Promise.resolve(cmd === "list_universes" ? listed : cmd.startsWith("list_") ? [] : undefined),
  );
});
afterEach(cleanup);

const rowOf = async (name: string) => (await screen.findByText(name)).closest("li") as HTMLElement;
const emit = (payload: CoreEvent) => act(() => coreListeners.forEach((tell) => tell({ payload })));

test("lists_recent_universes_including_unavailable_ones", async () => {
  render(<App />);
  expect(await screen.findByText("Vael")).toBeTruthy();
  expect(screen.getByText(/Gone is not a universe/)).toBeTruthy();
  expect(invoke).toHaveBeenCalledWith("list_universes", { showArchived: false });
});

test("show_archived_asks_for_archived_universes", async () => {
  render(<App />);
  await screen.findByText("Vael");
  fireEvent.click(screen.getByLabelText("Show archived"));
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("list_universes", { showArchived: true }));
});

test("row_actions_call_the_backend", async () => {
  render(<App />);
  const vael = await rowOf("Vael");
  fireEvent.click(within(vael).getByRole("button", { name: "Open Vael" }));
  expect(invoke).toHaveBeenCalledWith("open_universe", { path: "F:/Worlds/Vael" });
  fireEvent.click(within(vael).getByRole("button", { name: "Duplicate Vael" }));
  expect(invoke).toHaveBeenCalledWith("duplicate_universe", { path: "F:/Worlds/Vael" });
  fireEvent.click(within(vael).getByRole("button", { name: "Archive Vael" }));
  expect(invoke).toHaveBeenCalledWith("set_archived", { path: "F:/Worlds/Vael", archived: true });
  fireEvent.click(within(vael).getByRole("button", { name: "Remove Vael from list" }));
  expect(invoke).toHaveBeenCalledWith("forget_universe", { path: "F:/Worlds/Vael" });
});

test("archived_rows_offer_unarchive", async () => {
  listed = [row(info("Old", true))];
  render(<App />);
  const old = await rowOf("Old");
  expect(within(old).getByText("Archived")).toBeTruthy();
  fireEvent.click(within(old).getByRole("button", { name: "Unarchive Old" }));
  expect(invoke).toHaveBeenCalledWith("set_archived", { path: "F:/Worlds/Old", archived: false });
});

test("create_blank_or_from_a_template", async () => {
  render(<App />);
  await screen.findByText("Vael");
  fireEvent.change(screen.getByLabelText(/^Folder/), { target: { value: "F:/Worlds" } });
  fireEvent.change(screen.getByLabelText(/^Name/), { target: { value: "Ash" } });
  fireEvent.click(screen.getByRole("button", { name: "Create" }));
  expect(invoke).toHaveBeenCalledWith("create_universe", { parent: "F:/Worlds", name: "Ash", template: null, yearDays: 365 });
  fireEvent.change(screen.getByLabelText(/^Start from/), { target: { value: "F:/Worlds/Vael" } });
  fireEvent.change(screen.getByLabelText(/^Days per year/), { target: { value: "400" } });
  fireEvent.click(screen.getByRole("button", { name: "Create" }));
  expect(invoke).toHaveBeenCalledWith("create_universe", { parent: "F:/Worlds", name: "Ash", template: "F:/Worlds/Vael", yearDays: 400 });
});

test("open_and_close_follow_core_events", async () => {
  render(<App />);
  await vi.waitFor(() => expect(coreListeners).not.toEqual([]));
  emit({ type: "UniverseOpened", ...info("Vael") });
  expect(screen.getByRole("status").textContent).toContain("Vael");
  fireEvent.click(screen.getByRole("button", { name: "Close universe" }));
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("close_universe"));
  emit({ type: "UniverseClosed", id: "id-Vael" });
  expect(screen.getByRole("status").textContent).toContain("No universe open");
  expect(await screen.findByText("Vael")).toBeTruthy();
});

test("shows_core_error", async () => {
  invoke.mockImplementation((cmd: string) =>
    cmd === "list_universes" ? Promise.resolve([]) : Promise.reject({ kind: "NotAUniverse", message: "F:/x is not a universe" }),
  );
  render(<App />);
  fireEvent.change(screen.getByLabelText(/^Universe folder/), { target: { value: "F:/x" } });
  fireEvent.click(screen.getByRole("button", { name: "Open folder" }));
  expect((await screen.findByRole("alert")).textContent).toContain("F:/x is not a universe");
  expect(invoke).toHaveBeenCalledWith("open_universe", { path: "F:/x" });
});

test("clicking_a_universe_card_opens_it_but_its_other_buttons_do_not", async () => {
  render(<App />);
  fireEvent.click(await screen.findByText("Vael"));
  expect(invoke).toHaveBeenCalledWith("open_universe", { path: "F:/Worlds/Vael" });
  invoke.mockClear();
  fireEvent.click(within(await rowOf("Vael")).getByRole("button", { name: "Archive Vael" }));
  expect(invoke).not.toHaveBeenCalledWith("open_universe", expect.anything());
  fireEvent.click(screen.getByText(/Gone is not a universe/));
  expect(invoke).not.toHaveBeenCalledWith("open_universe", expect.anything());
});

test("a_window_close_request_is_answered_so_the_window_can_close", async () => {
  invoke.mockResolvedValue([]);
  render(<App />);
  await vi.waitFor(() => expect(closeListener).toBeDefined());
  closeListener!();
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("finish_close"));
});

test("right_clicking_a_universe_or_the_start_page_lists_what_you_can_do", async () => {
  render(<App />);
  const names = () => screen.getAllByRole("menuitem").map((i) => i.textContent!.trim());
  fireEvent.contextMenu(await screen.findByText("Vael"));
  expect(names()).toEqual(["Open", "Rename…", "Back up now", "Export", "Duplicate", "Archive", "Remove from list (keeps the folder)", "Choose a picture…"]);
  fireEvent.click(screen.getByRole("menuitem", { name: "Duplicate" }));
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("duplicate_universe", { path: "F:/Worlds/Vael" }));
  fireEvent.contextMenu(screen.getByText(/Gone is not a universe/));
  expect(names()).toEqual(["Remove from list (keeps the folder)"]);
  fireEvent.contextMenu(screen.getByText("Your universes"));
  expect(names()).toEqual(["New universe", "Open a universe folder", "Show archived universes", "Light mode", "Choose a picture…"]);
  fireEvent.click(screen.getByRole("menuitem", { name: "New universe" }));
  expect(document.activeElement).toBe(screen.getByLabelText("Folder"));
});

test("a_backup_is_restored_from_its_path_and_the_result_is_told", async () => {
  invoke.mockImplementation((cmd: string) =>
    Promise.resolve(cmd === "restore_backup" ? info("Vael (restored)") : cmd === "list_universes" ? listed : cmd.startsWith("list_") ? [] : undefined),
  );
  render(<App />);
  await screen.findByText("Vael");
  fireEvent.change(screen.getByLabelText("Backup file"), { target: { value: "E:/b.swsarchive" } });
  fireEvent.click(screen.getByRole("button", { name: "Restore" }));
  expect(await screen.findByText("Restored Vael (restored) to F:/Worlds/Vael (restored)")).toBeTruthy();
  expect(invoke).toHaveBeenCalledWith("restore_backup", { archive: "E:/b.swsarchive", folder: null });
});
