import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "./App";
import type { CoreEvent } from "./bindings/CoreEvent";

const invoke = vi.fn();
let listeners: ((e: { payload: CoreEvent }) => void)[] = [];
const tell = (e: { payload: CoreEvent }) => listeners.forEach((l) => l(e));
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, cb: (e: { payload: CoreEvent }) => void) => {
    if (name === "core-event") listeners.push(cb);
    return Promise.resolve(() => {});
  },
}));

const path = "F:/Worlds/Vael";
let name = "Vael";
const info = () => ({ id: "u1", name, path, schema_version: 7, created_at: "2026-12-21T00:00:00Z", archived: false });
let open = false;
beforeEach(() => {
  localStorage.clear();
  name = "Vael";
  open = false;
  listeners = [];
  invoke.mockReset();
  invoke.mockImplementation((cmd: string, args: { name?: string }) => {
    if (cmd === "list_universes") return Promise.resolve([{ path, last_opened: "2026-12-22T10:00:00Z", info: info(), problem: null }]);
    if (cmd === "rename_universe") {
      if (!args.name!.trim()) return Promise.reject({ kind: "InvalidName", message: "that name can't be used" });
      name = args.name!.trim();
      // The core says so for the open universe.
      if (open) tell({ payload: { type: "UniverseOpened", ...info() } });
      return Promise.resolve(info());
    }
    return Promise.resolve(cmd.startsWith("list_") ? [] : undefined);
  });
});
afterEach(cleanup);

const settle = () => act(async () => void (await new Promise((done) => setTimeout(done, 0))));
const box = () => screen.getByRole("textbox", { name: "Universe name" }) as HTMLInputElement;
const noBox = () => expect(screen.queryByRole("textbox", { name: "Universe name" })).toBeNull();
const write = async (text: string, key = "Enter") => {
  fireEvent.change(box(), { target: { value: text } });
  fireEvent.keyDown(box(), { key });
  await settle();
};
const card = () => document.querySelector<HTMLElement>(".universe-card")!;
const startRenaming = async () => {
  render(<App />);
  await screen.findByText("Vael");
  fireEvent.contextMenu(card());
  fireEvent.click(screen.getByRole("menuitem", { name: "Rename…" }));
};
const inside = async () => {
  open = true;
  render(<App />);
  await screen.findByText("Vael");
  await act(async () => tell({ payload: { type: "UniverseOpened", ...info() } }));
  await settle();
};
const h1 = () => screen.getByRole("heading", { level: 1 }).textContent;

test("a_card_is_renamed_in_place_from_its_menu", async () => {
  await startRenaming();
  expect(box().value).toBe("Vael");
  expect(document.activeElement).toBe(box());
  expect(within(card()).getByText("The folder on the disk keeps its name.")).toBeTruthy();
  expect(within(card()).getByText(path)).toBeTruthy();
  fireEvent.click(box());
  fireEvent.contextMenu(box()); // copy and paste, not the card's list
  expect(screen.queryByRole("menu")).toBeNull();
  fireEvent.click(card());
  await write("Cinder");
  expect(invoke).toHaveBeenCalledWith("rename_universe", { path, name: "Cinder" });
  expect(invoke).not.toHaveBeenCalledWith("open_universe", { path });
  noBox();
  expect(await screen.findByRole("button", { name: "Open Cinder" })).toBe(document.activeElement);
});

test("esc_and_the_same_name_change_nothing", async () => {
  await startRenaming();
  await write("Cinder", "Escape");
  noBox();
  expect(screen.getByText("Vael")).toBeTruthy();
  fireEvent.contextMenu(card());
  fireEvent.click(screen.getByRole("menuitem", { name: "Rename…" }));
  await write("Vael");
  noBox();
  expect(invoke).not.toHaveBeenCalledWith("rename_universe", expect.anything());
});

test("a_refusal_is_said_beside_the_box", async () => {
  await startRenaming();
  await write("  ");
  expect(screen.getByRole("alert").textContent).toBe("that name can't be used");
  expect(box().getAttribute("aria-invalid")).toBe("true");
});

test("leaving_the_box_keeps_the_name_typed", async () => {
  await startRenaming();
  fireEvent.change(box(), { target: { value: "Cinder" } });
  act(() => box().blur());
  await settle();
  expect(await screen.findByText("Cinder")).toBeTruthy();
});

for (const [how, start] of Object.entries({
  "the pencil": () => fireEvent.click(screen.getByRole("button", { name: "Rename universe" })),
  F2: () => fireEvent.keyDown(document.body, { key: "F2" }),
  "the right-click menu": () => {
    fireEvent.contextMenu(document.querySelector(".page")!);
    fireEvent.click(screen.getByRole("menuitem", { name: /^Rename…/ }));
  },
  "the list of commands": async () => {
    fireEvent.keyDown(window, { key: "P", ctrlKey: true, shiftKey: true });
    fireEvent.click(screen.getByRole("option", { name: "Rename universe" }));
  },
}))
  test(`the open universe is renamed with ${how}`, async () => {
    await inside();
    await start();
    await settle();
    await write("Cinder");
    noBox();
    expect(h1()).toBe("Cinder");
    expect(document.querySelector(".brand")!.textContent).toBe("Cinder");
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Rename universe" }));
  });
