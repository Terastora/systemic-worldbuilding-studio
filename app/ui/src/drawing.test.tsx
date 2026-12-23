import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { assetData } from "./api";
import { decoded, drawnAt, place, watchPixels } from "./drawing";
import { loadPictures } from "./pictures";
import Print from "./Print";
import Terrain from "./Terrain";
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
/** How many maps were drawn, and what melted into one. */
let maps: number[][];
let melted: number[][];
/** The size and scale of the screen; the first is null where the browser can't tell exact pixels. */
let exact: [number, number] | null;
let sized: Set<() => void>;
let scales: { query: string; told: () => void }[];
let sizes: unknown[][];
/** What part of it the last step made smaller. */
let cut: number[];
/** The canvases a picture went through on the way. */
let halves: number[][];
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
    constructor(private told: (all: object[]) => void) {}
    tell = () => this.told([{ contentRect: { width: 300, height: 200 }, devicePixelContentBoxSize: exact ? [{ inlineSize: exact[0], blockSize: exact[1] }] : undefined }]);
    observe(_: Element, how?: object) {
      if (how && !exact) throw new TypeError("no such box");
      sized.add(this.tell);
      setTimeout(this.tell);
    }
    unobserve() {}
    disconnect() {
      sized.delete(this.tell);
    }
  });
  exact = null;
  sized = new Set();
  scales = [];
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: false,
    addEventListener: (_: string, told: () => void) => scales.push({ query, told }),
    removeEventListener: (_: string, told: () => void) => (scales = scales.filter((s) => s.query !== query || s.told !== told)),
  }));
  vi.stubGlobal("ImageData", class {
    constructor(_: unknown, public width: number, public height: number) {}
  });
  own = [2560, 1600];
  vi.stubGlobal("createImageBitmap", async (_from: unknown, ...[x, y, w, h, to]: [number, number, number, number, { resizeWidth: number; resizeHeight: number; resizeQuality: string }]) => {
    if (to) {
      cut = [x, y, w, h];
      sizes.push([to.resizeWidth, to.resizeHeight, to.resizeQuality]);
      return { width: to.resizeWidth, height: to.resizeHeight, close() {} };
    }
    most = Math.max(most, ++open);
    await new Promise((r) => setTimeout(r, 5));
    during();
    return { width: own[0], height: own[1], close };
  });
  sizes = [];
  at = [];
  halves = [];
  maps = [];
  melted = [];
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(function (this: HTMLCanvasElement) { return ({
    drawImage: (from: object, ...to: number[]) => {
      if (to.length === 8 && !to[4] && !to[5]) halves.push([this.width, this.height]);
      if ("close" in from) at = to;
    },
    putImageData: (m: ImageData) => maps.push([m.width, m.height]),
    createLinearGradient: (...line: number[]) => (melted.push(line), { addColorStop() {} }),
    fillRect() {},
  }) as never; });
});
/** Until nothing waits to be decoded any more: the queue is one for all tests. */
const idle = () => decoded(async () => new ArrayBuffer(0), () => false, async () => {});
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
  await decoded(async () => new ArrayBuffer(1), () => wanted, use);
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
  // 2560 × 1600 cropped to 3 : 2, halved once, then the best method.
  expect([sizes, cut, halves]).toEqual([[[600, 400, "high"]], [0, 0, 1200, 800], [[1200, 800]]]);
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
  const ask = (sha: string, urgent?: boolean) => decoded(() => assetData(sha), () => true, async () => {}, urgent);
  await Promise.all([ask("f1"), ask("f2"), ask("f3"), ask("f9", true)]);
  expect(read()).toEqual(["f1", "f9", "f2", "f3"]);
  expect(most).toBe(1);
});

test("a_small_picture_is_enlarged_by_half_at_most_and_stands_in_the_middle", async () => {
  own = [100, 80];
  render(<Print sha="g1" />);
  act(() => watching[0].see(true));
  await settle();
  expect(at).toEqual([0, 0, 100, 80, 75, 40, 150, 120]);
  expect(maps).toEqual([[300, 200]]);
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

const RATIOS = [1, 1.25, 1.5, 2];

test.each(RATIOS)("a_header_at_scale_%s_enlarges_a_picture_no_more_than_it_must", (ratio) => {
  const [w, h] = [1280 * ratio, Math.round(330 * ratio)];
  for (const [width, height] of [[3840, 2560], [3840, 700], [2560, 3840]]) {
    const [x, y, pw, ph] = place("header", { width, height }, w, h)!;
    expect(pw <= width && ph <= height && x <= 0 && y <= 0 && x + pw >= w && y + ph >= h).toBe(true);
  }
  // Too narrow: its own size at the right edge.
  expect(place("round", { width: 20, height: 40 }, 80, 80)).toEqual([0, -28, 80, 160]);
  expect(place("header", { width: 900, height: 900 }, w, h)).toEqual([w - 900, Math.round((h - 900) * 0.35), 900, 900]);
  // Too low: as high as the header, but no more than half as large again.
  expect(place("header", { width: 480, height: h / 1.5 }, w, h)).toEqual([w - 720, 0, 720, h]);
  expect(place("header", { width: 3840, height: h - 1 }, w, h)![3]).toBe(h);
  expect(place("header", { width: 3840, height: h / 1.6 }, w, h)).toBeNull();
  expect(place("header", { width: 64, height: 64 }, w, h)).toBeNull();
  expect(place("header", { width: 480, height: h }, w, h)).toEqual([w - 480, 0, 480, h]);
});

test.each(RATIOS)("a_card_and_a_tile_at_scale_%s_are_filled_or_hold_the_picture_in_the_middle", (ratio) => {
  const [w, h] = [Math.round(300 * ratio), Math.round(200 * ratio)];
  for (const how of ["card", "tile"] as const) {
    for (const [width, height] of [[3840, 2560], [3840, 400], [400, 3840], [w, h], [w / 1.5, h / 1.5]]) {
      const [x, y, pw, ph] = place(how, { width, height }, w, h)!;
      expect(x <= 0 && y <= 0 && x + pw >= w && y + ph >= h && pw <= width * 1.5 + 1).toBe(true);
    }
    expect(place(how, { width: 20, height: 10 }, w, h)).toEqual([Math.round((w - 30) / 2), Math.round((h - 15) / 2), 30, 15]);
  }
  const tall = { width: w, height: h * 3 };
  expect(place("card", tall, w, h)![1]).toBe(Math.round(h * -2 * 0.35));
  expect(place("tile", tall, w, h)![1]).toBe(-h);
});

const shown = async (header: boolean, sha: string) => {
  invoke.mockImplementation(async (command: string) => (command === "list_pictures" ? { "entry:x": sha } : new ArrayBuffer(1)));
  await loadPictures();
  const view = render(<Terrain header={header} owner="entry:x" seed="x" />);
  act(() => watching[0].see(true));
  await settle();
  return view.container;
};

test("a_picture_that_covers_its_card_is_drawn_without_a_map", async () => {
  const page = await shown(false, "i1");
  expect(maps).toEqual([]);
  expect(sizes.at(-1)).toEqual([300, 200, "high"]);
  expect(page.querySelector(".scrim")).not.toBeNull();
});

test("a_picture_too_narrow_for_its_header_melts_into_the_map", async () => {
  own = [200, 400];
  const page = await shown(true, "i2");
  expect([at, maps, melted]).toEqual([[0, 70, 200, 200, 100, 0, 200, 200], [[300, 200]], [[100, 0, 190, 0]]]);
  expect(page.querySelector(".scrim")).not.toBeNull();
});

test("a_picture_too_low_for_its_header_leaves_the_map_as_it_is_without_one", async () => {
  own = [3840, 133];
  const page = await shown(true, "i3");
  expect([at, maps]).toEqual([[], [[300, 200]]]);
  expect(page.querySelector(".scrim")).toBeNull();
});

test("a_page_picture_that_cannot_be_read_leaves_the_map", async () => {
  const createImageBitmap = vi.fn().mockRejectedValue(new Error("damaged"));
  vi.stubGlobal("createImageBitmap", createImageBitmap);
  await shown(true, "i4");
  expect(createImageBitmap).toHaveBeenCalledTimes(1);
  expect(maps).toEqual([[300, 200]]);
});

test.each(RATIOS)("a_canvas_at_scale_%s_has_the_pixels_it_covers_and_its_map_no_more_than_it_needs", async (ratio) => {
  vi.stubGlobal("devicePixelRatio", ratio);
  exact = [Math.floor(300.4 * ratio), Math.floor(200.4 * ratio)];
  const { container } = render(<Terrain owner="entry:none" seed="x" />);
  act(() => watching[0].see(true));
  await settle();
  const canvas = container.querySelector("canvas")!;
  expect([canvas.width, canvas.height]).toEqual(exact);
  expect(maps).toEqual([ratio === 2 ? [450, 300] : exact]);
});

test("a_changed_scaling_of_the_screen_draws_again_once", async () => {
  const { container, unmount } = render(<><Terrain owner="entry:none" seed="x" /><Print sha="k1" /></>);
  act(() => watching.forEach((w) => w.see(true)));
  await settle();
  const canvases = [...container.querySelectorAll("canvas")];
  const pixels = () => canvases.map((c) => c.width);
  expect(pixels()).toEqual([300, 300]);
  // Told again of the same size: nothing to do.
  sized.forEach((tell) => tell());
  await settle(200);
  expect([maps.length, read().filter((s) => s === "k1").length]).toEqual([1, 1]);
  expect(new Set(scales.map((s) => s.query))).toEqual(new Set(["(resolution: 1dppx)"]));
  vi.stubGlobal("devicePixelRatio", 1.5);
  scales.forEach((s) => s.told());
  await settle(250);
  expect(pixels()).toEqual([450, 450]);
  expect([maps.length, read().filter((s) => s === "k1").length]).toEqual([2, 2]);
  expect(scales.map((s) => s.query)).toEqual(Array(2).fill("(resolution: 1.5dppx)"));
  unmount();
  expect([scales.length, sized.size]).toEqual([0, 0]);
});

test("a_scaling_that_leaves_the_pixels_as_they_were_is_told_too", async () => {
  exact = [600, 400];
  const changed = vi.fn();
  const stop = watchPixels(document.body, changed);
  await settle(20);
  vi.stubGlobal("devicePixelRatio", 2);
  scales.forEach((s) => s.told());
  await settle(20);
  stop();
  expect(changed.mock.calls).toEqual([[600, 400, 1], [600, 400, 2]]);
});

test.each([[400, 200], [0, 0]])("a_size_of_%s_by_%s_only_while_decoding_leaves_the_right_drawing", async (...other) => {
  exact = [300, 200];
  const { container } = render(<Terrain owner="entry:none" seed="x" />);
  const print = render(<Print sha={`m${other[0]}`} />).container;
  const now = (size: [number, number]) => ((exact = size), sized.forEach((tell) => tell()));
  during = () => {
    now(other);
    setTimeout(() => now([300, 200]), 30);
  };
  act(() => watching.forEach((w) => w.see(true)));
  await settle(300);
  for (const canvas of [container, print].map((c) => c.querySelector("canvas")!)) expect([canvas.width, canvas.height]).toEqual([300, 200]);
});

test("the_same_picture_waiting_twice_at_one_size_is_decoded_once", async () => {
  render(<><Print sha="l1" /><Print sha="l1" /></>);
  act(() => watching.forEach((w) => w.see(true)));
  await settle();
  expect(close).toHaveBeenCalledTimes(1);
});

test("an_enlarged_picture_is_cut_between_its_pixels_so_that_it_stands_where_it_was_placed", async () => {
  await drawnAt({ width: 10, height: 10, close } as unknown as ImageBitmap, [-150, 0, 1000, 1000], 400, 300);
  expect(at).toEqual([1.5, 0, 4, 3, 0, 0, 400, 300]);
  await drawnAt({ width: 1, height: 1, close } as unknown as ImageBitmap, [-600, -600, 1000, 1000], 400, 300);
  expect(at).toEqual([0.6, 0.6, 0.4, 0.3, 0, 0, 400, 300]);
});
