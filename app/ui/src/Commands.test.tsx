import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { Palette, ShortcutsDialog } from "./Commands";
import { COMMANDS, type CommandId, keysOf, refusal, setShortcut, type Shortcuts } from "./shortcuts";

const onClose = vi.fn();
beforeEach(() => {
  localStorage.clear();
  setShortcut();
  vi.clearAllMocks();
});
afterEach(cleanup);
const press = (key: string, more = {}) => ({ key, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...more });
const all = Object.fromEntries(Object.entries(COMMANDS).map(([id, c]) => [id, c])) as Shortcuts;

test("keys_are_named_the_same_whatever_the_case", () => {
  expect(keysOf(press("f", { ctrlKey: true, shiftKey: true }))).toBe("Ctrl+Shift+F");
  expect(keysOf(press("F", { metaKey: true, shiftKey: true }))).toBe("Ctrl+Shift+F");
  expect(keysOf(press("ArrowLeft", { altKey: true }))).toBe("Alt+Left");
  expect(keysOf(press("Control", { ctrlKey: true }))).toBeNull();
});

test("other_keyboard_layouts_give_the_same_keys", () => {
  expect(keysOf(press("я", { ctrlKey: true, code: "KeyZ" }))).toBe("Ctrl+Z");
  expect(keysOf(press("&", { ctrlKey: true, shiftKey: true, code: "Digit7" }))).toBe("Ctrl+Shift+7");
  expect(keysOf(press("y", { ctrlKey: true, code: "KeyZ" }))).toBe("Ctrl+Y"); // German: the letter counts
});

test("damaged_shortcuts_count_as_none", () => {
  localStorage.setItem("sws.shortcuts", '{"search":"G","back":7,"undo":"F8","redo":""}');
  render(<ShortcutsDialog onClose={onClose} />);
  const shown = (label: string) => screen.getByRole("button", { name: new RegExp(`^${label}:`) }).textContent;
  expect(["Search", "Back", "Undo", "Redo"].map(shown)).toEqual(["Ctrl+Shift+F", "Alt+Left", "F8", "None"]);
});

test("default_shortcuts_are_all_different", () => {
  const used = Object.values(all).filter(Boolean);
  expect(new Set(used).size).toBe(used.length);
});

test.each([
  ["Ctrl+C", "writing"], ["Ctrl+K", "writing"], ["G", "Hold Ctrl"], ["Shift+G", "Hold Ctrl"], ["Ctrl+Alt+Q", "characters"], ["Alt+F4", "system"], ["Ctrl+Shift+F", "Search"], ["Ctrl+Z", "writing"], ["Ctrl+Shift+7", "writing"], ["Shift+F10", "system"], ["Alt+Home", "Overview"],
])("%s_is_refused", (keys, why) => expect(refusal(keys, "back", all)).toContain(why));
test.each(["Ctrl+G", "Alt+Left", "F8", "Ctrl+Shift+G"])("%s_is_allowed", (keys) => expect(refusal(keys, "back", all)).toBeNull());

test("the_focus_returns_when_a_dialog_closes", () => {
  render(<button type="button">Before</button>);
  screen.getByText("Before").focus();
  for (const dialog of [<Palette commands={[]} onClose={onClose} />, <ShortcutsDialog onClose={onClose} />]) {
    const { unmount } = render(dialog);
    expect(document.activeElement).not.toBe(screen.getByText("Before"));
    unmount();
    expect(document.activeElement).toBe(screen.getByText("Before"));
  }
});

test("the_list_narrows_by_words_and_enter_runs_the_chosen_command", async () => {
  vi.useFakeTimers();
  const run = vi.fn();
  render(<Palette onClose={onClose} commands={[{ id: "undo", label: "Undo", icon: null, run }, { label: "New entry in Places", icon: null, run }, { label: "New entry in People", icon: null, run: () => run("people") }]} />);
  const input = screen.getByRole("combobox");
  expect(document.activeElement).toBe(input);
  expect(screen.getByText("Ctrl+Z")).toBeTruthy();
  fireEvent.change(input, { target: { value: "p new" } });
  expect(screen.getAllByRole("option")).toHaveLength(2);
  fireEvent.keyDown(input, { key: "ArrowDown" });
  fireEvent.keyDown(input, { key: "Enter" });
  await act(() => vi.advanceTimersByTimeAsync(5));
  expect(onClose).toHaveBeenCalledTimes(1);
  expect(run.mock.calls).toEqual([["people"]]);
  fireEvent.change(input, { target: { value: "zzz" } });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(screen.getByRole("status").textContent).toContain("No command");
  vi.useRealTimers();
});

test("a_new_command_leaves_the_author_their_keys", () => {
  localStorage.setItem("sws.shortcuts", '{"theme":"Ctrl+Shift+L"}');
  render(<ShortcutsDialog onClose={onClose} />);
  const all = screen.getAllByRole("button").map((b) => b.textContent);
  expect(all.filter((keys) => keys === "Ctrl+Shift+L")).toHaveLength(1);
});

test("a_shortcut_is_changed_by_pressing_the_new_keys", () => {
  render(<ShortcutsDialog onClose={onClose} />);
  const button = (label: string) => screen.getByRole("button", { name: new RegExp(`^${label}:`) });
  const stored = () => JSON.parse(localStorage.getItem("sws.shortcuts") ?? "null") as Partial<Record<CommandId, string>> | null;
  fireEvent.click(button("Search"));
  fireEvent.keyDown(button("Search"), { key: "c", ctrlKey: true });
  expect(screen.getByRole("status").textContent).toContain("writing");
  fireEvent.keyDown(button("Search"), { key: "g", ctrlKey: true });
  expect(button("Search").textContent).toBe("Ctrl+G");
  expect(stored()).toEqual({ search: "Ctrl+G" });
  fireEvent.click(button("Close page"));
  fireEvent.keyDown(button("Close page"), { key: "Backspace" });
  expect(button("Close page").textContent).toBe("None");
  fireEvent.click(button("Back"));
  fireEvent.keyDown(button("Back"), { key: "Escape" });
  expect(onClose).not.toHaveBeenCalled(); // Esc only ended the change
  expect(button("Back").textContent).toBe("Alt+Left");
  fireEvent.click(screen.getByRole("button", { name: "Reset all" }));
  expect(button("Search").textContent).toBe("Ctrl+Shift+F");
  expect(stored()).toBeNull();
});
