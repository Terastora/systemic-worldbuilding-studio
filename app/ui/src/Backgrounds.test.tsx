import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "./App";

const invoke = vi.fn();
let tell: ((event: { payload: unknown }) => void)[] = [];
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: (_: string, t: (typeof tell)[number]) => (tell.push(t), Promise.resolve(() => {})) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 11, created_at: "2026-12-21T00:00:00Z", archived: false };
const type = (type_id: string, name: string, parent_type_id: string | null = null) => ({ type_id, key: type_id, name, parent_type_id, count: 1 });
const ford = {
  id: "ford", type_id: "war", type_name: "War", name: "Two Fords", summary: "", body_md: "Text.", canon_status: "canon", canon_label: "Canon", attributes: "{}", dates_meta: "{}",
  linked_from: [], links: [], archived: false, own_version: true, aliases: [], tags: [], attachments: [{ sha256: "weir", name: "weir.png", caption: "", picture: true, kind: "PNG", bytes: 2e6, width: 640, height: 380 }],
};
let stored: Record<string, string>;
let holdEntry: Promise<void> | undefined;
beforeEach(() => {
  localStorage.clear();
  tell = [];
  stored = {};
  holdEntry = undefined;
  // Just enough of a layout to see whose picture the top of the page asks for.
  vi.stubGlobal("IntersectionObserver", class {
    constructor(private told: (all: { isIntersecting: boolean }[]) => void) {}
    observe(el: Element) {
      if (el.closest(".backdrop")) this.told([{ isIntersecting: true }]);
    }
    disconnect() {}
  });
  vi.stubGlobal("ResizeObserver", class {
    constructor(private told: (all: object[]) => void) {}
    observe = () => void setTimeout(() => this.told([{ contentRect: { width: 40, height: 10 } }]));
    unobserve() {}
    disconnect() {}
  });
  vi.stubGlobal("createImageBitmap", () => Promise.reject(new Error("not drawn here")));
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: { owner: string; sha256: string } | Uint8Array) => {
    if (cmd === "set_picture") stored[JSON.parse(new TextDecoder().decode(args as Uint8Array).split("\n")[0])[0]] = "new";
    const a = args as { owner: string; sha256: string };
    if (cmd === "use_as_picture") stored[a.owner] = a.sha256;
    if (cmd === "clear_picture") delete stored[a.owner];
    if (cmd === "get_entry") await holdEntry;
    return {
      list_universes: [], list_timelines: [{ id: "canon", name: "Canon", parent_id: null }], list_categories: [type("conflict", "Conflict"), type("war", "War", "conflict")],
      list_entries: [ford], get_entry: ford, list_pictures: { ...stored }, calendar_year_days: 365, picture_data: new ArrayBuffer(1), unused_files: { count: 0, bytes: 0, files: [] },
    }[cmd];
  });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const settle = (ms = 40) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));
const universe = async () => {
  render(<App />);
  await settle();
  act(() => tell.forEach((t) => t({ payload: { type: "UniverseOpened", ...vael } })));
  await settle();
};
const sidebar = () => within(screen.getByRole("navigation", { name: "Encyclopedia" }));
const press = async (name: string | RegExp) => {
  fireEvent.click(sidebar().getByRole("button", { name }));
  await settle();
};
const openWar = async () => {
  fireEvent.click(document.querySelector('.page [data-picture="type:war"]')!);
  await settle();
};
const openFord = async () => {
  await universe();
  await press(/^War/);
  invoke.mockClear();
  await press("Two Fords");
};
/** Whose pictures were asked for since the last look. Only the top of the page draws here. */
const behind = () => {
  const owners = [...new Set(invoke.mock.calls.filter((c) => c[0] === "picture_data").map((c) => c[1].owner))];
  invoke.mockClear();
  return owners;
};
const labels = () => screen.getAllByRole("menuitem").map((i) => i.childNodes[2]?.textContent ?? i.textContent!.trim());
const menu = () => {
  fireEvent.click(screen.getByRole("button", { name: "Picture and background" }));
  return labels();
};
const pick = async (name: string) => {
  fireEvent.click(screen.getByRole("menuitem", { name }));
  await settle();
};

test("an_entry_shows_its_background_then_its_types_then_the_nearest_parents_and_never_a_portrait", async () => {
  stored = { "entry:ford": "a", "type:war": "b", "type:conflict": "c", universe: "d" };
  await openFord();
  expect(behind()).toEqual([]);
  for (const [owner, sha] of [["background:type:conflict", "e"], ["background:type:war", "f"], ["background:entry:ford", "g"]]) {
    cleanup();
    stored[owner] = sha;
    await openFord();
    expect(behind()).toEqual([owner]);
  }
});

test("a_type_and_the_overview_show_their_background_and_else_their_picture", async () => {
  stored = { universe: "d", "type:war": "b" };
  await universe();
  expect(behind()).toEqual(["universe"]);
  await openWar();
  expect(behind()).toEqual(["type:war"]);
  cleanup();
  stored = { ...stored, "background:universe": "h", "background:type:war": "f" };
  await universe();
  expect(behind()).toEqual(["background:universe"]);
  await openWar();
  expect(behind()).toEqual(["background:type:war"]);
});

test("while_an_entry_loads_the_last_background_stays", async () => {
  stored = { "background:type:war": "f" };
  await universe();
  await openWar();
  expect(behind()).toEqual(["background:type:war"]);
  const drawn = vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
  let go = () => {};
  holdEntry = new Promise((done) => (go = done));
  fireEvent.click(document.querySelector('.page [data-picture="entry:ford"]')!);
  await settle();
  // Nothing is drawn meanwhile: not the entry's map either.
  expect([behind(), drawn.mock.calls.length]).toEqual([[], 0]);
  go();
  await settle();
  expect(behind()).toEqual(["background:type:war"]);
});

test("the_menu_of_an_entry_has_lines_for_itself_and_for_its_type", async () => {
  await openFord();
  const [entry, war] = ["this entry", "all entries of War"];
  expect(menu()).toEqual(["Choose a picture…", `Choose a background for ${entry}…`, `Choose a background for ${war}…`]);
  fireEvent.click(screen.getByRole("menuitem", { name: "Choose a picture…" }));
  const file = Object.assign(new File(["x"], "maud.png", { type: "image/png" }), { arrayBuffer: async () => new ArrayBuffer(1) });
  fireEvent.change(screen.getByLabelText("Picture file"), { target: { files: [file] } });
  await settle();
  expect(stored).toEqual({ "entry:ford": "new" });

  // The portrait as background, with a click.
  expect(menu()).toEqual(["Change picture…", "Go back to the drawn map", `Choose a background for ${entry}…`, `Use its picture as background for ${entry}`, `Choose a background for ${war}…`]);
  await pick(`Use its picture as background for ${entry}`);
  expect(stored["background:entry:ford"]).toBe("new");
  expect(behind()).toEqual(["background:entry:ford"]);

  menu();
  fireEvent.click(screen.getByRole("menuitem", { name: `Choose a background for ${war}…` }));
  fireEvent.change(screen.getByLabelText("Picture file"), { target: { files: [file] } });
  await settle();
  expect(stored["background:type:war"]).toBe("new");
  expect(menu()).toEqual([
    "Change picture…", "Go back to the drawn map", `Change the background for ${entry}…`, "Go back to the background of War", `Change the background for ${war}…`, `No background for ${war}`,
  ]);
  await pick("Go back to the background of War");
  expect(behind()).toEqual(["background:type:war"]);
  menu();
  await pick(`No background for ${war}`);
  expect(stored).toEqual({ "entry:ford": "new" });
});

test("a_type_and_the_overview_have_their_own_lines", async () => {
  stored = { "type:war": "b", "background:universe": "h" };
  await universe();
  expect(menu()).toEqual(["Choose a picture…", "Change the background for this page…", "No background for this page"]);
  await openWar();
  expect(menu()).toEqual(["Change picture…", "Go back to the drawn map", "Choose a background for all entries of War…", "Use its picture as background for all entries of War"]);
  await pick("Use its picture as background for all entries of War");
  expect(stored["background:type:war"]).toBe("b");
});

test("a_picture_of_the_entry_can_be_its_background", async () => {
  await openFord();
  fireEvent.contextMenu(screen.getByRole("button", { name: "View large: weir.png" }));
  await pick("Use as background");
  expect(stored).toEqual({ "background:entry:ford": "weir" });
  expect(behind()).toEqual(["background:entry:ford"]);
  expect(document.body.textContent).toContain("weir.png is the background of this page now");
});
