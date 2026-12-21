import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "./App";
import type { CoreEvent } from "./bindings/CoreEvent";

const invoke = vi.fn();
let coreListener: ((e: { payload: CoreEvent }) => void) | undefined;

vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (_name: string, cb: (e: { payload: CoreEvent }) => void) => {
    coreListener = cb;
    return Promise.resolve(() => {});
  },
}));

beforeEach(() => {
  invoke.mockReset();
  coreListener = undefined;
});
afterEach(cleanup);

test("shows_core_error", async () => {
  invoke.mockRejectedValue({ kind: "NotAUniverse", message: "F:/x is not a universe" });
  render(<App />);
  fireEvent.change(screen.getByLabelText(/^Folder/), { target: { value: "F:/x" } });
  fireEvent.click(screen.getByRole("button", { name: "Open" }));
  expect((await screen.findByRole("alert")).textContent).toContain("F:/x is not a universe");
  expect(invoke).toHaveBeenCalledWith("open_universe", { path: "F:/x" });
});

test("create_sends_parent_folder_and_name", async () => {
  invoke.mockResolvedValue({});
  render(<App />);
  fireEvent.change(screen.getByLabelText(/^Folder/), { target: { value: "F:/Worlds" } });
  fireEvent.change(screen.getByLabelText(/^Name/), { target: { value: "Vael" } });
  fireEvent.click(screen.getByRole("button", { name: "Create" }));
  expect(invoke).toHaveBeenCalledWith("create_universe", { parent: "F:/Worlds", name: "Vael" });
  expect(screen.getByText(/new universe gets its own folder/i)).toBeTruthy();
});

test("status_follows_core_event", async () => {
  render(<App />);
  await vi.waitFor(() => expect(coreListener).toBeDefined());
  act(() =>
    coreListener!({
      payload: {
        type: "UniverseOpened",
        id: "0190",
        name: "Test Universe",
        path: "F:/Test Universe",
        schema_version: 1,
        created_at: "2026-12-21T00:00:00Z",
      },
    }),
  );
  expect(screen.getByRole("status").textContent).toContain("Test Universe");
});
