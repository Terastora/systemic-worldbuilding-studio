import { act, renderHook } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { Graph } from "./api";
import { useChartPictures } from "./chartPictures";

const now = vi.hoisted(() => ({ chosen: {} as Record<string, string>, placed: {} as Record<string, object>, square: vi.fn() }));
vi.mock("./pictures", async (real) => ({ ...(await real<object>()), usePictures: () => now.chosen, useFramings: () => now.placed }));
vi.mock("./drawing", async (real) => ({ ...(await real<object>()), square: now.square }));

const graph = { nodes: ["a", "b", "c"].map((id) => ({ id })) } as Graph;
/** Ends the reading of a picture. */
let ready: Record<string, (canvas: object) => void>;
const arrive = (sha: string) => act(async () => (ready[sha]({ sha }), await new Promise((r) => setTimeout(r, 80))));
const shown = (map: Map<string, unknown>) => [...map].map(([id, c]) => `${id} ${(c as { sha: string }).sha}`);
beforeEach(() => {
  ready = {};
  now.chosen = { "entry:a": "one", "entry:b": "two" };
  now.placed = {};
  now.square.mockReset().mockImplementation((sha: string) => new Promise((done) => (ready[sha] = done)));
});

test("none_is_read_while_the_chart_is_too_small_to_show_them", async () => {
  const { result, rerender } = renderHook(({ large }) => useChartPictures(graph, large), { initialProps: { large: false } });
  expect(now.square).not.toHaveBeenCalled();
  rerender({ large: true });
  await arrive("two");
  expect(shown(result.current)).toEqual(["b two"]);
  await arrive("one");
  expect(shown(result.current)).toEqual(["b two", "a one"]);
});

test("a_changed_or_removed_picture_goes_at_once_and_a_late_one_is_not_taken", async () => {
  const { result, rerender } = renderHook(() => useChartPictures(graph, true));
  await arrive("one");
  const late = ready.two;
  now.chosen = { "entry:b": "three", "entry:c": "one" };
  rerender();
  expect(shown(result.current)).toEqual([]);
  await act(async () => (late({ sha: "two" }), await new Promise((r) => setTimeout(r, 80))));
  expect(shown(result.current)).toEqual([]);
  await arrive("three");
  await arrive("one");
  expect(shown(result.current)).toEqual(["b three", "c one"]);
});

test("a_picture_stands_where_the_author_placed_it_in_rounds", async () => {
  now.placed = { "entry:a": { all: [0, 0, 1], round: [0.5, 0.25, 2] }, "entry:b": { header: [0, 0, 3] } };
  const { result, rerender } = renderHook(() => useChartPictures(graph, true));
  const sets = () => now.square.mock.calls.map(([sha, , , set]) => [sha, set]);
  expect(sets()).toEqual([["one", [0.5, 0.25, 2]], ["two", undefined]]);
  await arrive("one");
  await arrive("two");
  now.square.mockClear();
  now.placed = { "entry:a": { all: [1, 0, 1] } };
  rerender();
  expect(shown(result.current)).toEqual(["b two"]);
  expect(sets()).toContainEqual(["one", [1, 0, 1]]);
});
