import { renderHook } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { Entry } from "./api";
import { useUndo } from "./undo";

// A small stand-in for the core: every restore adds a save with the old state.
type Save = { seq: number; state: string; at?: string };
let worlds: Record<string, Save[]>;
const invoke = vi.fn(async (c: string, a: { id: string; seq: number }) => {
  const saves = worlds[a.id];
  if (c === "entry_history") return saves.map((s) => ({ seq: s.seq, changed_at: s.at ?? "2026-01-01T00:00:00.000Z", changes: [`to ${s.state}`] }));
  const { state } = saves.find((s) => s.seq === a.seq)!;
  saves.unshift({ seq: saves[0].seq + 1, state });
  return { entry: { name: state }, problems: [] };
});
vi.mock("@tauri-apps/api/core", () => ({ invoke: (c: string, a: { id: string; seq: number }) => invoke(c, a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
const entry = { id: "i" } as Entry;
const nameOf = (done: unknown) => (done as { saved: { entry: { name: string } } } | null)?.saved.entry.name;

beforeEach(() => {
  invoke.mockReset();
  const saves = () => ["c", "b", "a"].map((state, i) => ({ seq: 3 - i, state }));
  worlds = { i: saves(), j: saves() };
});

test("undo_and_redo_walk_the_saves_and_a_new_change_ends_redo", async () => {
  const step = renderHook(() => useUndo()).result.current;
  const go = async (by: 1 | -1) => {
    const done = await step("canon", entry, by);
    return done && done !== "elsewhere" && [done.saved.entry.name, ...done.changes];
  };
  expect(await go(-1)).toBeNull();
  expect(await go(1)).toEqual(["b", "to c"]);
  expect(await go(1)).toEqual(["a", "to b"]);
  expect(await go(1)).toBeNull();
  expect(await go(-1)).toEqual(["b", "to b"]);
  expect(await go(-1)).toEqual(["c", "to c"]);
  expect(await go(-1)).toBeNull();
  expect(await go(1)).toEqual(["b", "to c"]);
  worlds.i.unshift({ seq: worlds.i[0].seq + 1, state: "d" });
  expect(await go(-1)).toBeNull();
  expect(await go(1)).toEqual(["b", "to d"]);
  // What was undone before "d", and its undoing, are passed over.
  expect(await go(1)).toEqual(["a", "to b"]);
});

test("the_same_change_undone_twice_is_not_done_again_by_a_third_undo", async () => {
  const step = renderHook(() => useUndo()).result.current;
  const go = async () => nameOf(await step("canon", entry, 1));
  const again = () => worlds.i.unshift({ seq: worlds.i[0].seq + 1, state: "c" });
  expect(await go()).toBe("b");
  again();
  expect(await go()).toBe("b");
  again();
  expect(await go()).toBe("b");
  expect(await go()).toBe("a");
  expect(await go()).toBeUndefined();
});

test("a_step_deleted_after_a_new_change_still_ends_undo", async () => {
  const step = renderHook(() => useUndo()).result.current;
  await step("canon", entry, 1);
  worlds.i.unshift({ seq: worlds.i[0].seq + 1, state: "d" });
  worlds.i = worlds.i.filter((s) => s.state !== "a");
  expect(nameOf(await step("canon", entry, 1))).toBe("b");
  expect(await step("canon", entry, 1)).toBeNull();
});

test("quick_presses_are_done_one_after_another", async () => {
  const step = renderHook(() => useUndo()).result.current;
  const both = await Promise.all([step("canon", entry, 1), step("canon", entry, 1)]);
  expect(both.map((b) => b && b !== "elsewhere" && b.saved.entry.name)).toEqual(["b", "a"]);
  expect(invoke.mock.calls.filter((c) => c[0] === "restore_revision").at(-1)![1]).toMatchObject({ archiving: true });
});

test("each_entry_keeps_its_own_place", async () => {
  const step = renderHook(() => useUndo()).result.current;
  const name = async (id: string) => nameOf(await step("canon", { id } as Entry, 1));
  expect([await name("i"), await name("j"), await name("i")]).toEqual(["b", "b", "a"]);
});

test("an_undo_right_after_a_save_waits_until_that_save_counts_as_its_own", async () => {
  worlds.i[0].at = new Date().toISOString();
  const step = renderHook(() => useUndo()).result.current;
  const start = Date.now();
  await step("canon", entry, 1);
  expect(Date.now() - start).toBeGreaterThanOrEqual(500);
  // A clock that was wrong by years costs no more than that.
  worlds.j[0].at = "2099-01-01T00:00:00.000Z";
  const again = Date.now();
  await step("canon", { id: "j" } as Entry, 1);
  expect(Date.now() - again).toBeLessThan(900);
});

test("a_step_deleted_by_keeping_less_ends_undo", async () => {
  const step = renderHook(() => useUndo()).result.current;
  await step("canon", entry, 1);
  worlds.i = worlds.i.filter((s) => s.state !== "a");
  expect(await step("canon", entry, 1)).toBeNull();
  expect(nameOf(await step("canon", entry, -1))).toBe("c");
});

test("a_save_that_only_moved_relationships_is_not_passed_over", async () => {
  invoke.mockImplementation(async (c, a) => {
    const saves = worlds[a.id];
    if (c === "entry_history") return saves.map((s) => ({ seq: s.seq, changed_at: "2026-01-01T00:00:00.000Z", changes: ["Relationships"] }));
    return { entry: { id: "i", name: "c" }, problems: [], relationships_changed: true } as never;
  });
  const step = renderHook(() => useUndo()).result.current;
  const done = await step("canon", { id: "i", name: "c" } as Entry, 1);
  expect(done && done !== "elsewhere" && done.changes).toEqual(["Relationships"]);
  expect(invoke.mock.calls.filter((c) => c[0] === "restore_revision").length).toBe(1);
});

test("where_the_entry_comes_from_elsewhere_only_relationships_are_taken_back", async () => {
  const step = renderHook(() => useUndo()).result.current;
  expect(await step("canon", entry, 1, true)).toBe("elsewhere");
  // With nothing to take back, that is what is said.
  expect(await step("canon", entry, -1, true)).toBeNull();
  expect(invoke.mock.calls.some((c) => c[0] === "restore_revision")).toBe(false);
});

test("a_save_that_changes_nothing_now_is_passed_over", async () => {
  // As the core answers it: the state of "b" is what is on the page already.
  invoke.mockImplementation(async (c, a) => {
    const saves = worlds[a.id];
    if (c === "entry_history") return saves.map((s) => ({ seq: s.seq, changed_at: "2026-01-01T00:00:00.000Z", changes: [`to ${s.state}`] }));
    return { entry: { id: "i", name: saves.find((s) => s.seq === a.seq)!.state }, problems: [] } as never;
  });
  const step = renderHook(() => useUndo()).result.current;
  const done = await step("canon", { id: "i", name: "b" } as Entry, 1);
  expect(done && done !== "elsewhere" && [done.saved.entry.name, done.changes]).toEqual(["a", ["to b"]]);
});

test("a_file_that_is_gone_for_good_is_told_and_no_other_change_is_taken_back", async () => {
  const same = { id: "i", name: "c", attachments: [] } as unknown as Entry;
  const core = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (c, a) => (c === "restore_revision" ? (await core(c, a), { entry: same, problems: [], files_gone: ["map.png"] }) : core(c, a)) as never);
  const step = renderHook(() => useUndo()).result.current;
  const done = await step("canon", same, 1);
  expect(done).toMatchObject({ saved: { files_gone: ["map.png"] } });
  expect(invoke.mock.calls.filter((c) => c[0] === "restore_revision").length).toBe(1);
});
