import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import Print, { decoded } from "./Print";
import Viewer from "./Viewer";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

// The test browser neither lays out nor draws: just enough of both to see what is decoded, and when.
let watching: { see: (near: boolean) => void }[];
let open = 0;
let most = 0;
let own: [number, number];
/** Happens while a picture is being decoded. */
let during = () => {};
/** Where the last picture was drawn: x, y, width and height. */
let at: number[];
let sizes: unknown[][];
const close = vi.fn(() => void open--);
beforeEach(() => {
  watching = [];
  open = most = 0;
  during = () => {};
  close.mockClear();
  invoke.mockReset();
  invoke.mockResolvedValue(new ArrayBuffer(1));
  vi.stubGlobal("IntersectionObserver", class {
    constructor(told: (all: { isIntersecting: boolean }[]) => void) {
      watching.push({ see: (near) => told([{ isIntersecting: near }]) });
    }
    observe() {}
    disconnect() {}
  });
  vi.stubGlobal("ResizeObserver", class {
    constructor(private told: (all: { contentRect: { width: number; height: number } }[]) => void) {}
    observe() {
      setTimeout(() => this.told([{ contentRect: { width: 300, height: 200 } }]));
    }
    disconnect() {}
  });
  own = [2560, 1600];
  vi.stubGlobal("createImageBitmap", async (_from: unknown, to?: { resizeWidth: number; resizeHeight: number; resizeQuality: string }) => {
    if (to) {
      sizes.push([to.resizeWidth, to.resizeHeight, to.resizeQuality]);
      return { width: to.resizeWidth, height: to.resizeHeight, close() {} };
    }
    most = Math.max(most, ++open);
    await new Promise((r) => setTimeout(r, 5));
    during();
    return { width: own[0], height: own[1], close };
  });
  sizes = [];
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({ drawImage: (_: unknown, ...to: number[]) => (at = to) } as never);
});
/** Until nothing waits to be decoded any more: the queue is one for all tests. */
const idle = () => decoded("", () => false, () => [0, 0], () => {});
afterEach(async () => {
  cleanup();
  await idle();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});
const settle = (ms = 100) => act(async () => (await new Promise((r) => setTimeout(r, ms)), idle()));
const read = () => invoke.mock.calls.map((c) => c[1].sha256);

test("only_pictures_near_the_view_are_decoded_one_at_a_time_and_let_go_again", async () => {
  const { container } = render(<>{["a1", "a2", "a3", "a4"].map((sha) => <Print key={sha} sha={sha} />)}</>);
  await settle();
  expect(read()).toEqual([]);
  act(() => watching.slice(0, 3).forEach((w) => w.see(true)));
  act(() => watching[2].see(false)); // scrolled past before its turn
  await settle();
  expect(read()).toEqual(["a1", "a2"]);
  expect(most).toBe(1);
  expect(close).toHaveBeenCalledTimes(2);
  const canvas = container.querySelector("canvas")!;
  expect([canvas.width, canvas.height]).toEqual([300, 200]);
  act(() => watching[0].see(false));
  expect(canvas.width * canvas.height).toBe(0);
  // Back again: from the small one that was kept.
  act(() => watching[0].see(true));
  await settle();
  expect(canvas.width).toBe(300);
  expect(read()).toEqual(["a1", "a2"]);
});

test("a_picture_that_cannot_be_read_says_so_and_the_next_is_still_drawn", async () => {
  invoke.mockRejectedValueOnce({ kind: "Refused", message: "damaged" });
  const { container } = render(<><Print sha="b1" /><Print sha="b2" /></>);
  act(() => watching.forEach((w) => w.see(true)));
  await settle();
  expect(container.textContent).toBe("This picture can't be shown");
  expect(read()).toEqual(["b1", "b2"]);
});

test("one_that_is_left_while_it_is_decoded_is_closed_and_not_used", async () => {
  let wanted = true;
  const use = vi.fn();
  during = () => (wanted = false);
  await decoded("c1", () => wanted, (i) => [i.width, i.height], use);
  expect(use).not.toHaveBeenCalled();
  expect(close).toHaveBeenCalledTimes(1);
});

test("pictures_are_drawn_in_the_screens_own_pixels", async () => {
  vi.stubGlobal("devicePixelRatio", 2);
  const { container } = render(<Print sha="d1" />);
  act(() => watching[0].see(true));
  await settle();
  const canvas = container.querySelector("canvas")!;
  expect([canvas.width, canvas.height]).toEqual([600, 400]);
  expect(sizes).toEqual([[640, 400, "high"]]);
});

test.each([[[2560, 1600], [600, 375], "300px"], [[200, 100], [200, 100], "100px"]] as [[number, number], number[], string][])(
  "a_picture_of_%s_shown_large_fits_and_is_never_larger_than_it_is",
  async (size, drawn, width) => {
    vi.stubGlobal("devicePixelRatio", 2);
    own = size;
    render(<Viewer pictures={[{ sha256: "e1", name: "e.png", caption: "" }]} start="e1" mark={() => ""} onClose={() => {}} />);
    await settle();
    const canvas = document.querySelector<HTMLCanvasElement>(".viewer canvas")!;
    expect([canvas.width, canvas.height]).toEqual(drawn);
    expect(canvas.style.width).toBe(width);
  },
);

test("the_picture_shown_large_goes_before_the_small_ones_that_wait", async () => {
  const ask = (sha: string, urgent?: boolean) => decoded(sha, () => true, (i) => [i.width, i.height], () => {}, urgent);
  await Promise.all([ask("f1"), ask("f2"), ask("f3"), ask("f9", true)]);
  expect(read()).toEqual(["f1", "f9", "f2", "f3"]);
  expect(most).toBe(1);
});

test("a_small_picture_is_enlarged_by_half_at_most_and_stands_in_the_middle", async () => {
  own = [100, 80];
  render(<Print sha="g1" />);
  act(() => watching[0].see(true));
  await settle();
  expect(at).toEqual([75, 40, 150, 120]);
});

test("a_picture_that_can_be_read_after_all_no_longer_says_it_cannot", async () => {
  invoke.mockRejectedValueOnce({ kind: "Io", message: "busy" });
  const { container } = render(<Print sha="h1" />);
  act(() => watching[0].see(true));
  await settle();
  expect(container.textContent).toBe("This picture can't be shown");
  act(() => watching[0].see(false));
  act(() => watching[0].see(true));
  await settle();
  expect(container.textContent).toBe("");
});
