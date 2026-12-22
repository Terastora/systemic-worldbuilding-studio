import { renderHook } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { Entry } from "./api";
import { useUndo } from "./undo";

// A small stand-in for the core: every restore adds a save with the old state.
let saves: { seq: number; state: string }[];
const invoke = vi.fn(async (c: string, a: { seq: number }) => {
  if (c === "entry_history") return saves.map((s) => ({ seq: s.seq, changed_at: "", changes: [`to ${s.state}`] }));
  const { state } = saves.find((s) => s.seq === a.seq)!;
  saves.unshift({ seq: saves[0].seq + 1, state });
  return { entry: { name: state }, problems: [] };
});
vi.mock("@tauri-apps/api/core", () => ({ invoke: (c: string, a: { seq: number }) => invoke(c, a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
const entry = { id: "i" } as Entry;

beforeEach(() => {
  saves = ["c", "b", "a"].map((state, i) => ({ seq: 3 - i, state }));
});

test("undo_and_redo_walk_the_saves_and_a_new_change_ends_redo", async () => {
  const step = renderHook(() => useUndo()).result.current;
  const go = async (by: 1 | -1) => {
    const done = await step("canon", entry, by);
    return done && [done.saved.entry.name, ...done.changes];
  };
  expect(await go(-1)).toBeNull();
  expect(await go(1)).toEqual(["b", "to c"]);
  expect(await go(1)).toEqual(["a", "to b"]);
  expect(await go(1)).toBeNull();
  expect(await go(-1)).toEqual(["b", "to b"]);
  expect(await go(-1)).toEqual(["c", "to c"]);
  expect(await go(-1)).toBeNull();
  expect(await go(1)).toEqual(["b", "to c"]);
  saves.unshift({ seq: saves[0].seq + 1, state: "d" });
  expect(await go(-1)).toBeNull();
  expect(await go(1)).toEqual(["b", "to d"]);
});

test("quick_presses_are_done_one_after_another", async () => {
  const step = renderHook(() => useUndo()).result.current;
  const both = await Promise.all([step("canon", entry, 1), step("canon", entry, 1)]);
  expect(both.map((b) => b?.saved.entry.name)).toEqual(["b", "a"]);
  expect(invoke.mock.calls.filter((c) => c[0] === "restore_revision").at(-1)![1]).toMatchObject({ archiving: true });
});
