import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import Backups from "./Backups";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const auto = { path: "F:/W/Vael/backups/auto-1.swsarchive", created_at: "2026-12-22T10:00:00Z", bytes: 2_500_000, automatic: true };
const broken = { path: "F:/W/Vael/backups/half.swsarchive", created_at: null, bytes: 10, automatic: false };
let answers: Record<string, unknown>;
beforeEach(async () => {
  answers = { list_backups: [auto, broken], backups_kept: 3, back_up: auto, restore_backup: { path: "F:/W/Vael (restored)" } };
  invoke.mockReset();
  invoke.mockImplementation((cmd: string) => (answers[cmd] instanceof Error ? Promise.reject(answers[cmd]) : Promise.resolve(answers[cmd])));
  render(<Backups path="F:/W/Vael" />);
  await act(async () => {});
});
afterEach(cleanup);
const click = (name: string | RegExp) => act(async () => void fireEvent.click(screen.getByRole("button", { name })));

test("lists_backups_and_only_offers_to_restore_readable_ones", async () => {
  expect(screen.getByText("2026-12-22 10:00 UTC")).toBeTruthy();
  expect(screen.getByText("2.5 MB")).toBeTruthy();
  expect(screen.getByText("Can't be read: half.swsarchive")).toBeTruthy();
  await click(/^Restore as a new universe/);
  expect(invoke).toHaveBeenCalledWith("restore_backup", { archive: auto.path, folder: null });
  expect(screen.getByRole("status").textContent).toContain("Restored to F:/W/Vael (restored)");
});

test("backs_up_into_the_folder_typed_in_and_explains_a_failure", async () => {
  await click("Back up now");
  expect(invoke).toHaveBeenCalledWith("back_up", { path: "F:/W/Vael", folder: null });
  fireEvent.change(screen.getByLabelText(/^Folder/), { target: { value: " E:/Safe " } });
  answers.back_up = new Error("the drive is full");
  await click("Back up now");
  expect(invoke).toHaveBeenCalledWith("back_up", { path: "F:/W/Vael", folder: "E:/Safe" });
  expect(screen.getByRole("alert").textContent).toBe("the drive is full");
});

test("the_number_to_keep_is_saved_and_must_make_sense", async () => {
  const keep = screen.getByLabelText(/^Automatic backups to keep/) as HTMLInputElement;
  expect(keep.value).toBe("3");
  fireEvent.change(keep, { target: { value: "-1" } });
  fireEvent.blur(keep);
  expect(screen.getByRole("alert").textContent).toContain("0 or more");
  fireEvent.change(keep, { target: { value: "0" } });
  await act(async () => void fireEvent.blur(keep));
  expect(invoke.mock.calls.filter(([c]) => c === "set_backups_kept")).toEqual([["set_backups_kept", { keep: 0 }]]);
});
