import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Entry, PastEntry, Revision } from "./api";
import type { Editor } from "./EntryEditor";
import EntryHistory, { compareTexts, HistorySetting, sittings } from "./History";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const now = { id: "i", box_caption: "", sources: "", author_notes: "", name: "Ilse Varn", summary: "Gone", body_md: "One.\n\nTwo, new.\n\nThree.", canon_status: "canon", canon_label: "Canon", attributes: '{"house":"h1"}', dates_meta: "{}", dates_unread: [], own_version: true, aliases: ["Owl"], tags: [], attachments: [], calculated: [] } as unknown as Entry;
const then: PastEntry = { name: "Ilse", summary: "Gone", body_md: "One.\n\nTwo.\n\nThree.", canon_status: "canon", canon_label: "Canon", attributes: '{"house":"h2","alive":true}', dates_meta: '{"from":{"entered":"year 3"}}', box_caption: "", sources: "", author_notes: "", aliases: ["Owl"], tags: ["coast"], attachments: [], archived: false, worked_out_now: ["Nickname"] };
const save = (seq: number, minute: number, ...changes: string[]): Revision => ({ seq, changed_at: new Date(2026, 0, 5, 12, minute).toISOString(), changes });
const editor = (status = "saved") =>
  ({
    status,
    waiting: () => waits,
    fields: [{ key: "house", label: "House", kind: "reference", options: [] }, { key: "alive", label: "Alive", options: [] }],
    linked: (id: string) => ({ h1: { id, name: "Varn" }, h2: { id, name: "Holt", archived: true } })[id],
  }) as unknown as Editor;
const onClose = vi.fn(), onRestored = vi.fn();
const settle = () => act(async () => {});
const calls = (name: string) => invoke.mock.calls.filter((c) => c[0] === name).map((c) => c[1]);
let saves: Revision[];
let waits = false;
const open = async (status?: string, timelineName: string | null = null) => {
  render(<EntryHistory ed={editor(status)} now={now} kinds={[]} timeline="canon" timelineName={timelineName} onClose={onClose} onRestored={onRestored} />);
  await settle();
};

beforeEach(() => {
  vi.clearAllMocks();
  waits = false;
  saves = [save(9, 50, "Article"), save(8, 49, "Name"), save(5, 20, "Article"), save(4, 19, "Article", "House"), save(1, 0, "Created")];
  invoke.mockImplementation(async (c: string) => (c === "entry_history" ? saves : c === "past_entry" ? then : c === "restore_revision" ? { entry: now, problems: [] } : undefined));
});
afterEach(cleanup);

test("saves_without_a_long_pause_are_one_line", () => {
  expect(sittings(saves).map((run) => run.map((s) => s.seq))).toEqual([[9, 8], [5, 4], [1]]);
  expect(sittings([])).toEqual([]);
});

test("texts_are_compared_block_by_block", () => {
  const signs = (a: string, b: string) => compareTexts(a, b).map((p) => `${{ same: "=", back: "+", away: "-" }[p.change]}${p.block.textContent}`);
  expect(signs(then.body_md, now.body_md)).toEqual(["=One.", "-Two, new.", "+Two.", "=Three."]);
  expect(signs("", "A\n\nB")).toEqual(["-A", "-B"]);
  expect(signs("A\n\nB", "")).toEqual(["+A", "+B"]);
  expect(signs("A\n\nB\n\nC\n\nD", "B\n\nX\n\nD\n\nE")).toEqual(["+A", "=B", "-X", "+C", "=D", "-E"]);
  expect(signs("A\n\nA", "A\n\nA\n\nA")).toEqual(["=A", "=A", "-A"]);
  expect(signs("A\r\nb\r\n\r\nB", "A\nb\n\nB\n").every((s) => s.startsWith("="))).toBe(true);
  expect(signs("    code", "code")).toEqual(["-code", "+code"]);
});

test("the_version_before_this_sitting_is_shown_with_what_restoring_changes", async () => {
  await open();
  expect(calls("past_entry")).toEqual([{ timeline: "canon", id: "i", seq: 5 }]);
  const rows = [...document.querySelectorAll(".past-values tbody tr")].map((r) => [...r.children].map((c) => c.textContent));
  expect(rows).toEqual([
    ["Name", "Ilse Varn", "Ilse"],
    ["From", "—", "year 3"],
    ["House", "Varn", "Holt"],
    ["Alive", "—", "Yes"],
    ["Tags", "—", "coast"],
  ]);
  expect(document.querySelector(".past-block.back")!.textContent).toBe("Comes backTwo.");
  expect(document.querySelector(".past-block.away")!.textContent).toBe("Goes awayTwo, new.");
  expect(screen.getByText("Worked out now, so what was typed there stays out: Nickname")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: /Restore this version/ }));
  await settle();
  expect(calls("restore_revision")).toEqual([{ timeline: "canon", id: "i", seq: 5, archiving: false }]);
  expect(onRestored).toHaveBeenCalledTimes(1);
});

test("date_fields_and_missing_names_read_as_words", async () => {
  const date = (n: number) => ({ entered: `year ${n}`, lo: n * 1e9, hi: n * 1e9 });
  const ed = { ...editor(), fields: [{ key: "born", label: "Born", options: [] }, { key: "house", label: "House", kind: "reference", options: [] }], linked: () => ({ id: "h1", name: "" }) } as unknown as Editor;
  const is = { ...now, name: "", attributes: JSON.stringify({ born: { from: date(3), to: date(4) }, house: "h1" }) };
  const was = { ...then, tags: [], dates_meta: "{}", dates_unread: [], attributes: '{"born":"year 2"}' };
  invoke.mockImplementation(async (c: string) => (c === "entry_history" ? saves : was));
  render(<EntryHistory ed={ed} now={is} kinds={[]} timeline="canon" timelineName={null} onClose={onClose} onRestored={onRestored} />);
  await settle();
  expect(screen.getByRole("dialog", { name: "History of (no name)" })).toBeTruthy();
  const rows = [...document.querySelectorAll(".past-values tbody tr")].map((r) => [...r.children].map((c) => c.textContent));
  expect(rows).toEqual([
    ["Name", "(no name)", "Ilse"],
    ["Born", "year 3 – year 4", "year 2"],
    ["House", "(no name)", "—"],
  ]);
});

test("a_line_opens_into_its_single_saves", async () => {
  await open();
  const list = within(screen.getByRole("navigation", { name: "Versions" }));
  expect(list.getAllByRole("button", { pressed: false }).length + 1).toBe(3);
  fireEvent.click(list.getAllByRole("button", { name: /^2 saves/ })[1]);
  fireEvent.click(document.querySelector<HTMLElement>(".past-saves button")!);
  await settle();
  expect(calls("past_entry").at(-1)).toEqual({ timeline: "canon", id: "i", seq: 4 });
});

test("the_present_state_and_an_unchanged_entry_have_nothing_to_restore", async () => {
  saves = [save(1, 0, "Created")];
  await open();
  expect(screen.getByText(/Nothing has changed since this was created/)).toBeTruthy();
  const button = screen.getByRole("button", { name: /Restore this version/ });
  expect(button.getAttribute("aria-disabled")).toBe("true");
  fireEvent.click(button);
  expect(calls("restore_revision")).toEqual([]);
});

test.each(["error", "saving"])("nothing_is_restored_under_a_change_that_is_not_saved_%s", async (status) => {
  await open(status);
  fireEvent.click(screen.getByRole("button", { name: /Restore this version/ }));
  expect(screen.getByRole("alert").textContent).toContain("isn't saved yet");
  expect(calls("restore_revision")).toEqual([]);
});

test("nothing_is_restored_under_a_save_that_is_still_waiting", async () => {
  // Coming back to a page, its status says nothing of a save sent on leaving.
  waits = true;
  await open("idle");
  fireEvent.click(screen.getByRole("button", { name: /Restore this version/ }));
  await settle();
  expect(calls("restore_revision")).toEqual([]);
});

test("a_failed_restore_says_so_and_can_be_tried_again", async () => {
  await open(undefined, "Alt");
  expect(screen.getByText(/every timeline shares those/)).toBeTruthy();
  invoke.mockRejectedValueOnce({ kind: "Db", message: "disk is full" });
  fireEvent.click(screen.getByRole("button", { name: /Restore this version/ }));
  await settle();
  expect(screen.getByRole("alert").textContent).toContain("disk is full");
  fireEvent.click(screen.getByRole("button", { name: /Restore this version/ }));
  await settle();
  expect(onRestored).toHaveBeenCalledTimes(1);
});

test("focus_stays_in_the_dialog_and_escape_closes", async () => {
  await open();
  const dialog = screen.getByRole("dialog");
  expect(document.activeElement).toBe(dialog);
  fireEvent.keyDown(dialog, { key: "Tab", shiftKey: true });
  expect(document.activeElement!.textContent).toContain("Restore this version");
  fireEvent.keyDown(dialog, { key: "Tab" });
  expect(dialog.contains(document.activeElement) && document.activeElement !== dialog).toBe(true);
  fireEvent.keyDown(dialog, { key: "Escape" });
  expect(onClose).toHaveBeenCalledTimes(1);
});

test("keeping_less_asks_before_it_deletes", async () => {
  let info = { keep_days: null as number | null, changes: 1200, bytes: 5_000_000 };
  invoke.mockImplementation(async (c: string, a?: { days: number | null }) => {
    if (c === "history_older_than") return { keep_days: a!.days, changes: a!.days === 365 ? 0 : 900, bytes: 4_000_000 };
    if (c === "set_history_days") info = { ...info, keep_days: a!.days };
    return info;
  });
  render(<HistorySetting />);
  await settle();
  expect(screen.getByText(/5.0 MB/)).toBeTruthy();
  const pick = async (value: string) => {
    fireEvent.change(screen.getByLabelText("Keep"), { target: { value } });
    await settle();
  };
  await pick("90");
  expect(screen.getByRole("alert").textContent).toContain("900");
  expect(calls("set_history_days")).toEqual([]);
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect((screen.getByLabelText("Keep") as HTMLSelectElement).value).toBe("");
  await pick("90");
  fireEvent.click(screen.getByRole("button", { name: "Delete them" }));
  await settle();
  await pick("365"); // nothing that old: no question
  await pick("");
  expect(calls("set_history_days")).toEqual([{ days: 90 }, { days: 365 }, { days: null }]);
});

test("says_that_restoring_leaves_relationships_as_they_are", async () => {
  const before = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (c: string) => (c === "entry_history" ? [{ seq: 1, changed_at: "2026-01-01T00:00:00Z", changes: ["Relationships"] }] : before(c)));
  render(<EntryHistory ed={{ fields: [], targets: {} } as never} now={now} kinds={[]} timeline="canon" timelineName={null} onClose={() => {}} onRestored={() => {}} />);
  expect(await screen.findByText(/leaves relationships as they are/)).toBeTruthy();
});
