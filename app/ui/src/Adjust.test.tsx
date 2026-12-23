import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { framedAs, melt, moved, place, resized, smallest } from "./drawing";
import { framedIn, PageMenu } from "./pictures";
import Terrain from "./Terrain";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const portrait = { width: 600, height: 800 };
const landscape = { width: 2000, height: 1000 };

test("a_placed_picture_stands_flush_or_anywhere_between_larger_or_smaller", () => {
  // Filling 1000 × 300, the portrait is 1000 × 1333.
  expect(place("header", portrait, 1000, 300, [0.5, 0, 1])).toEqual([0, 0, 1000, 1333]);
  expect(place("header", portrait, 1000, 300, [0.5, 1, 1])).toEqual([0, -1033, 1000, 1333]);
  expect(place("header", portrait, 1000, 300, [1, 0, 0.2])).toEqual([800, 0, 200, 267]);
  expect(place("header", portrait, 1000, 300, [0, 1, 0.2])).toEqual([0, 33, 200, 267]);
  // What the author sets goes past our limits: a small one, enlarged ten times.
  expect(place("header", { width: 100, height: 50 }, 1000, 300, [0, 0, 1])).toEqual([0, 0, 1000, 500]);
  expect(place("card", { width: 100, height: 50 }, 1000, 300, [0, 0, 2])).toEqual([0, 0, 2000, 1000]);
});

test("adjusting_starts_from_what_is_seen", () => {
  for (const [how, image, w, h] of [["header", portrait, 1000, 300], ["header", landscape, 1000, 300], ["header", { width: 700, height: 400 }, 1000, 330], ["card", portrait, 176, 96], ["card", { width: 80, height: 40 }, 176, 96]] as const) {
    const now = place(how, image, w, h)!;
    place(how, image, w, h, framedAs(how, image, w, h))!.forEach((n, i) => expect(Math.abs(n - now[i])).toBeLessThanOrEqual(1));
  }
  // Unasked, a narrow one stands clear of a panel beside the page; what the author placed stays, and a wide one too.
  const small = { width: 300, height: 300 };
  expect(place("header", small, 1000, 300, undefined, 311)).toEqual([389, 0, 300, 300]);
  expect(place("header", { width: 800, height: 400 }, 1000, 300, undefined, 311)![0]).toBe(0);
  expect(place("header", landscape, 1000, 300, undefined, 311)).toEqual(place("header", landscape, 1000, 300));
  expect(place("header", small, 1000, 300, [1, 0, 0.3], 311)).toEqual([700, 0, 300, 300]);
  expect(place("header", small, 1000, 300, framedAs("header", small, 1000, 300, 311))).toEqual([389, 0, 300, 300]);
  // One too low to be shown unasked comes in whole, as high as the frame.
  expect(place("header", { width: 200, height: 100 }, 1000, 300)).toBeNull();
  expect(place("header", { width: 200, height: 100 }, 1000, 300, framedAs("header", { width: 200, height: 100 }, 1000, 300))).toEqual([400, 0, 600, 300]);
  expect(place("header", { width: 200, height: 100 }, 1000, 300, framedAs("header", { width: 200, height: 100 }, 1000, 300, 311))).toEqual([89, 0, 600, 300]);
});

test("pushing_moves_by_what_the_hand_moved_and_stops_at_the_edges", () => {
  const large = moved([0.5, 0.5, 1], portrait, 1000, 300, 30, 100);
  expect(place("card", portrait, 1000, 300, large)).toEqual([0, -417, 1000, 1333]); // Nothing to move across.
  const small = moved([0, 0, 0.2], portrait, 1000, 300, 100, 10);
  expect(place("card", portrait, 1000, 300, small)).toEqual([100, 10, 200, 267]);
  expect(moved(small, portrait, 1000, 300, 9999, -9999)).toEqual([1, 0, 0.2]);
  expect(moved([0.5, 0.5, 1], portrait, 1000, 300, 0, -9999)).toEqual([0.5, 1, 1]);
});

test("another_size_keeps_what_is_under_the_pointer_and_ends_at_the_limits", () => {
  // The point at 100 across stays there; down, the picture is still higher than the frame and leaves nothing free.
  expect(place("card", portrait, 1000, 300, resized([0, 0, 0.5], portrait, 1000, 300, 0.25, [100, 100]))).toEqual([50, 0, 250, 333]);
  expect(resized([1, 0, 0.2], portrait, 1000, 300, 0.4)).toEqual([1, 0, 0.4]);
  expect(resized([1, 0, 1], portrait, 1000, 300, 99)[2]).toBe(4);
  // Small enough to be seen whole, however long it is.
  expect(resized([1, 0, 1], portrait, 1000, 300, 0)[2]).toBeCloseTo(0.225, 3);
  expect(smallest(landscape, 1000, 500)).toBe(0.25);
  expect(smallest({ width: 1, height: 1000 }, 1000, 300)).toBe(0.05);
});

test("every_free_edge_melts", () => {
  const lines: number[][] = [];
  const pen = { createLinearGradient: (...l: number[]) => (lines.push(l), { addColorStop() {} }), fillRect() {} } as unknown as CanvasRenderingContext2D;
  melt(pen, [0, 0, 1000, 400], 1000, 300);
  expect(lines).toEqual([]);
  melt(pen, [800, 0, 200, 300], 1000, 300);
  expect(lines.splice(0)).toEqual([[800, 0, 890, 0]]);
  melt(pen, [100, 50, 200, 100], 1000, 300);
  expect(lines).toEqual([[100, 0, 140, 0], [300, 0, 260, 0], [0, 50, 0, 70], [0, 150, 0, 130]]);
});

test("a_place_without_its_own_position_takes_the_shared_one_but_never_the_top_of_a_page", () => {
  expect(framedIn({ all: [0, 0, 1], round: [1, 1, 1] }, "card")).toEqual([0, 0, 1]);
  expect(framedIn({ all: [0, 0, 1], round: [1, 1, 1] }, "round")).toEqual([1, 1, 1]);
  expect(framedIn({ all: [0, 0, 1] }, "header")).toBeUndefined();
  expect(framedIn(undefined, "card")).toBeUndefined();
});

let framings: Record<string, object>;
let refuse: boolean;
let picture: string;
const onError = vi.fn();
let drawn: number[][];
beforeEach(() => {
  framings = {};
  refuse = false;
  picture = "abc";
  onError.mockClear();
  drawn = [];
  vi.stubGlobal("ResizeObserver", class {
    constructor(private told: (all: object[]) => void) {}
    observe = () => void setTimeout(() => this.told([{ contentRect: { width: 1000, height: 300 } }]));
    unobserve() {}
    disconnect() {}
  });
  vi.stubGlobal("ImageData", class {});
  vi.stubGlobal("createImageBitmap", async () => ({ ...portrait, close() {} }));
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
    drawImage: (from: object, ...at: number[]) => "close" in from && drawn.push(at),
    putImageData() {}, createLinearGradient: () => ({ addColorStop() {} }), fillRect() {},
  } as never);
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, a: { owner: string; framing: object }) => {
    if (cmd === "set_framing") {
      if (refuse) throw { kind: "Refused", message: "Another picture was chosen meanwhile" };
      framings[a.owner] = a.framing;
    }
    return { list_pictures: { "entry:ford": picture, "background:type:war": "war", "type:war": "t" }, list_framings: { ...framings }, picture_data: new ArrayBuffer(1) }[cmd];
  });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});
const settle = (ms = 60) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));
const page = async (top = "entry:ford", more = {}) => {
  render(
    <div className="wide">
      <div className="backdrop"><Terrain header owner={top} seed="ford" /></div>
      <PageMenu page={{ owner: "entry:ford", name: "Two Fords" }} items={() => []} typesOf={() => [{ type_id: "war", name: "War" }]} top={{ owner: top, seed: "ford", zoom: 250, ...more }} onError={onError} />
    </div>,
  );
  await settle();
};
const open = async (line: string) => {
  fireEvent.click(screen.getByRole("button", { name: "Picture and background" }));
  fireEvent.click(screen.getByRole("menuitem", { name: line }));
  await settle();
};
const TOP = "Adjust position and size at the top of the page…";
const CARDS = "Adjust position and size on cards and in lists…";
const surface = () => screen.getByRole("application", { name: "The picture's position" });
const button = (name: string) => screen.getByRole("button", { name });
const press = (key: string, more = {}) => fireEvent.keyDown(surface(), { key, ...more });
const saved = () => invoke.mock.calls.filter((c) => c[0] === "set_framing").map((c) => c[1]);

test("the_picture_at_the_top_is_placed_on_the_page_itself_with_keys_and_saved", async () => {
  await page();
  await open(TOP);
  expect(document.activeElement).toBe(surface());
  expect(document.querySelector("[data-adjusting] > .backdrop canvas")).toBeTruthy();
  // As it stood: 600 wide at the right, no larger than itself.
  expect(drawn.at(-1)).toEqual([400, -175, 600, 800]);
  press("ArrowLeft");
  press("ArrowUp", { shiftKey: true });
  expect(drawn.at(-1)).toEqual([392, -215, 600, 800]);
  press("+");
  expect(screen.getByRole("slider").getAttribute("aria-valuetext")).toBe("66 %");
  fireEvent.click(button("Save"));
  await settle(400);
  expect(saved()).toEqual([{ owner: "entry:ford", sha256: "abc", framing: { header: [0.98, 0.43, 0.66] } }]);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(document.querySelector("[data-adjusting]")).toBeNull();
});

test("wheel_touchpad_pinch_and_drag_each_do_what_they_do_elsewhere", async () => {
  await page();
  await open(TOP);
  const wheel = (init: object) => {
    const e = new WheelEvent("wheel", { bubbles: true, cancelable: true, clientX: 700, clientY: 100, ...init });
    if ("notch" in init) Object.defineProperty(e, "wheelDeltaY", { value: init.notch });
    act(() => void surface().dispatchEvent(e));
    expect(e.defaultPrevented).toBe(true);
    return drawn.at(-1)!;
  };
  const [, , before] = drawn.at(-1)!;
  // A notch of a mouse makes it larger where the pointer is.
  expect(wheel({ deltaY: -100, notch: 120 })[2]).toBeCloseTo(before * 1.1, -1);
  // Pinching together makes it smaller.
  expect(wheel({ deltaY: 8, ctrlKey: true, notch: -24 })[2]).toBeLessThan(before * 1.1);
  const [x, y, size] = drawn.at(-1)!;
  // Two fingers push it.
  const [x2, y2, size2] = wheel({ deltaX: 20, deltaY: 11, notch: -33 });
  expect([x - x2, y - y2, size2]).toEqual([20, 11, size]);
  const pointer = (type: string, clientX: number, clientY: number, pointerId = 1) => act(() => void surface().dispatchEvent(Object.assign(new MouseEvent(type, { bubbles: true, clientX, clientY }), { pointerId })));
  pointer("pointerdown", 500, 100);
  pointer("pointermove", 460, 90);
  pointer("pointerup", 460, 90);
  pointer("pointermove", 0, 0);
  expect(drawn.at(-1)).toEqual([x2 - 40, y2 - 10, size, expect.any(Number)]);
});

test("the_line_says_when_it_gets_soft_and_start_again_and_escape_take_back", async () => {
  framings = { "entry:ford": { header: [0, 0, 4], all: [0.5, 0.5, 2] } };
  await page();
  await open(TOP);
  expect(drawn.at(-1)).toEqual([0, 0, 4000, 5333]);
  expect(screen.getByText("It gets soft: shown at 6.7 times its own size")).toBeTruthy();
  fireEvent.click(button("Fill"));
  expect(drawn.at(-1)!.slice(2)).toEqual([1000, 1333]);
  fireEvent.click(button("Start again"));
  expect(screen.getByText("Sharp on this screen")).toBeTruthy();
  press("Escape");
  await settle();
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(saved()).toEqual([]);
  await open(TOP);
  fireEvent.click(button("Start again"));
  refuse = true;
  fireEvent.click(button("Save"));
  await settle(400);
  expect(screen.getByRole("alert").textContent).toBe("Another picture was chosen meanwhile");
  refuse = false;
  fireEvent.click(button("Save"));
  await settle(400);
  // The rest stays; the top is as unasked again.
  expect(saved().at(-1)!.framing).toEqual({ header: undefined, all: [0.5, 0.5, 2] });
});

test("a_types_background_says_that_it_moves_for_all_its_entries", async () => {
  await page("background:type:war");
  await open(TOP);
  expect(screen.getByRole("dialog").getAttribute("aria-label")).toContain("all entries of War");
});

test("cards_and_rounds_move_together_until_one_is_chosen", async () => {
  framings = { "entry:ford": { header: [1, 0, 0.5] } };
  await page();
  await open(CARDS);
  const dialog = within(screen.getByRole("dialog", { name: "Adjust the picture of Two Fords" }));
  fireEvent.click(button("Fill"));
  press("ArrowDown", { shiftKey: true });
  fireEvent.click(dialog.getByRole("radio", { name: /^In rounds/ }));
  await settle();
  fireEvent.click(button("Larger"));
  expect(dialog.getByRole("radio", { name: /In rounds\s*its own position/ })).toBeTruthy();
  fireEvent.click(button("Save"));
  await settle(400);
  const { all, round, card, header } = saved()[0].framing;
  expect([card, header]).toEqual([undefined, [1, 0, 0.5]]);
  expect([all[2], round[2]]).toEqual([1, 1.1]);
  expect(all[1]).toBeLessThan(0.35);
});

test("after_choosing_a_picture_adjusting_it_is_offered", async () => {
  await page();
  fireEvent.click(button("Picture and background"));
  fireEvent.click(screen.getByRole("menuitem", { name: "Change picture…" }));
  const file = Object.assign(new File(["x"], "maud.png", { type: "image/png" }), { arrayBuffer: async () => new ArrayBuffer(1) });
  fireEvent.change(screen.getByLabelText("Picture file"), { target: { files: [file] } });
  await settle();
  expect(document.querySelector(".toast")!.textContent).toContain("The picture is stored.");
  fireEvent.click(button("Adjust position and size"));
  await settle();
  expect(screen.getByRole("dialog").className).toContain("adjust-top");
  expect(document.querySelector(".toast")).toBeNull();
});

test("the_offer_stays_while_it_is_used_and_gives_the_focus_to_the_picture_button", async () => {
  await page();
  vi.useFakeTimers();
  try {
    fireEvent.click(button("Picture and background"));
    fireEvent.click(screen.getByRole("menuitem", { name: "Change picture…" }));
    const file = Object.assign(new File(["x"], "maud.png", { type: "image/png" }), { arrayBuffer: async () => new ArrayBuffer(1) });
    fireEvent.change(screen.getByLabelText("Picture file"), { target: { files: [file] } });
    await act(() => vi.advanceTimersByTimeAsync(50));
    act(() => button("Adjust position and size").focus());
    await act(() => vi.advanceTimersByTimeAsync(25000));
    expect(button("Adjust position and size")).toBeTruthy();
    act(() => button("Picture and background").focus());
    await act(() => vi.advanceTimersByTimeAsync(10000));
    expect(document.querySelector(".toast")).toBeNull();
  } finally {
    vi.useRealTimers();
  }
  await open("Change picture…");
  const file = Object.assign(new File(["x"], "maud.png", { type: "image/png" }), { arrayBuffer: async () => new ArrayBuffer(1) });
  fireEvent.change(screen.getByLabelText("Picture file"), { target: { files: [file] } });
  await settle();
  act(() => button("Adjust position and size").focus());
  fireEvent.click(button("Adjust position and size"));
  await settle();
  press("Escape");
  expect(document.activeElement).toBe(button("Picture and background"));
});

test("a_position_never_goes_to_a_picture_chosen_meanwhile", async () => {
  await page();
  await open(TOP);
  press("ArrowLeft");
  // Another program changed it: the core refuses, and the window closes with the reason.
  picture = "other";
  refuse = true;
  fireEvent.click(button("Save"));
  await settle(400);
  expect(saved().at(-1)).toMatchObject({ sha256: "abc" });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(onError).toHaveBeenLastCalledWith("The picture was changed or removed meanwhile, so its position was not saved.");
});

test("a_click_beside_the_controls_keeps_the_keys_and_a_narrower_window_keeps_the_page_back", async () => {
  await page();
  await open(TOP);
  const dialog = screen.getByRole("dialog");
  act(() => dialog.focus());
  expect(document.activeElement).toBe(dialog);
  // React writes the class anew.
  document.querySelector(".wide")!.className = "wide slim";
  expect(document.querySelector("[data-adjusting] > .backdrop")).toBeTruthy();
  fireEvent.keyDown(dialog, { key: "ArrowLeft" });
  expect(drawn.at(-1)).toEqual([392, -175, 600, 800]);
  await settle(600);
  expect(screen.getByText("98 % from the left, 35 % from the top, size 60 %")).toBeTruthy();
  fireEvent.keyDown(dialog, { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
  await open(CARDS);
  act(() => screen.getByRole("dialog").focus());
  expect(document.activeElement).toBe(screen.getByRole("dialog"));
});

test("beside_a_panel_adjusting_starts_left_of_it", async () => {
  await page("entry:ford", { beside: 311 });
  await open(TOP);
  expect(drawn.at(-1)).toEqual([89, -175, 600, 800]);
  press("ArrowRight");
  expect(drawn.at(-1)).toEqual([97, -175, 600, 800]);
});

test("the_last_pages_picture_can_not_be_adjusted_while_the_next_page_loads", async () => {
  await page("entry:ford", { stale: true });
  fireEvent.click(button("Picture and background"));
  expect(screen.queryByRole("menuitem", { name: TOP })).toBeNull();
});
