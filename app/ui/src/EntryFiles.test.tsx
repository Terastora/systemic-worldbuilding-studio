import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { CoreEvent, EntryFiles as Info } from "./api";
import EntryFiles from "./EntryFiles";

const invoke = vi.fn();
let tell: (e: { payload: CoreEvent }) => void;
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: (_: string, cb: typeof tell) => ((tell = cb), Promise.resolve(() => {})) }));

const report = { path: "F:\\W\\Vael\\Entries", last_change: 9, entries: 16, written: 2, removed: 0, left_alone: [] as string[], skipped: [] as { file: string; why: string }[] };
const now = new Date().toISOString();
const base: Info = { on: true, path: "F:\\W\\Vael\\Entries", writing: false, waiting: false, report, ended_at: now, stopped: null };
let info: Info;
beforeEach(() => {
  info = base;
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: { on: boolean }) => (cmd === "set_entry_files" ? (info = { ...info, on: args.on, waiting: args.on, report: null, ended_at: null }) : info));
});
afterEach(cleanup);
const show = async (more: Partial<Info> = {}) => {
  info = { ...base, ...more };
  render(<EntryFiles />);
  await screen.findByRole("region", { name: "Entries as files" });
};
const state = () => screen.getByRole("status").textContent;

test("it says where the files are, how many, and since when", async () => {
  await show();
  screen.getByText("F:\\W\\Vael\\Entries");
  const time = new Date(now).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  expect(state()).toBe(`Up to date since ${time} · 16 files`);
  expect(screen.queryByRole("alert")).toBeNull();
});

test("the checkbox switches it off, and says that the files stay", async () => {
  await show();
  const box = screen.getByRole("checkbox", { name: "Keep the copy up to date" }) as HTMLInputElement;
  expect(box.checked).toBe(true);
  await act(async () => void fireEvent.click(box));
  expect(invoke).toHaveBeenLastCalledWith("set_entry_files", { on: false });
  expect(box.checked).toBe(false);
  expect(state()).toContain("The files that are there stay");
  await act(async () => void fireEvent.click(box));
  expect(state()).toBe("The files are written in a moment.");
});

test("it follows a run while the overview is open", async () => {
  await show({ report: null, ended_at: null, waiting: true });
  expect(state()).toBe("The files are written in a moment.");
  info = { ...info, writing: true };
  await act(async () => tell({ payload: { type: "EntryFilesChanged" } }));
  expect(state()).toBe("Writing…");
  info = base;
  await act(async () => tell({ payload: { type: "EntryFilesChanged" } }));
  expect(state()).toContain("Up to date since");
  const asked = invoke.mock.calls.length;
  await act(async () => tell({ payload: { type: "UniverseClosed", id: "x" } }));
  expect(invoke.mock.calls.length).toBe(asked);
});

test("newer changes are not called up to date", async () => {
  await show({ waiting: true });
  expect(state()).toMatch(/^Last written .* · 16 files\. What has changed since follows/);
});

test("it says why it stopped", async () => {
  await show({ report: null, stopped: "the disk is full" });
  expect(screen.getByRole("alert").textContent).toMatch(/^The copy stopped: the disk is full\. /);
  expect(screen.queryByText(/Up to date/)).toBeNull();
});

test("changed and skipped files are named, the first five of them", async () => {
  await show({ report: { ...report, left_alone: ["The river country/Vailford.md"], skipped: [1, 2, 3, 4, 5, 6, 7].map((n) => ({ file: `A/${n}.md`, why: "another program is using it" })) } });
  screen.getByText("The river country\\Vailford.md");
  screen.getByText(/^1 file was changed or put there outside the app, so it is left as it is:/);
  screen.getByText(/^7 files are not up to date/);
  expect(screen.getAllByRole("listitem").map((l) => l.textContent)).toEqual([...[1, 2, 3, 4, 5].map((n) => `A\\${n}.md: another program is using it`), "and 2 more"]);
  expect(state()).toMatch(/^Last written/);
});

test("many changed files are cut short too", async () => {
  await show({ report: { ...report, left_alone: Array.from({ length: 17 }, (_, n) => `${n}.md`) } });
  const all = screen.getByText(/^17 files were changed or put there outside the app/).textContent!;
  expect(all).toContain("0.md, 1.md, 2.md, 3.md, 4.md and 12 more. ");
});

test("a setting that can't be saved is said", async () => {
  await show();
  invoke.mockRejectedValueOnce({ kind: "Db", message: "no" });
  await act(async () => void fireEvent.click(screen.getByRole("checkbox")));
  expect(screen.getByRole("alert").textContent).toBe("no");
  expect((screen.getByRole("checkbox") as HTMLInputElement).checked).toBe(true);
});
