import { act, cleanup, createEvent, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Attachment, AttachmentEdit } from "./api";
import App from "./App";
import type { CoreEvent } from "./bindings/CoreEvent";
import { bodyEditor } from "./testing";
import css from "./theme.css?raw";

// The whole app on a small stand-in for the core, which keeps one history per entry.
const invoke = vi.fn();
let tell: ((e: { payload: CoreEvent }) => void)[] = [];
let askClose = () => {};
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, cb: never) => {
    if (name === "core-event") tell.push(cb);
    else askClose = cb;
    return Promise.resolve(() => {});
  },
}));

// The test browser has no layout: a drop is nowhere in the text.
document.elementFromPoint = () => null;
const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 8, created_at: "2026-12-21T00:00:00Z", archived: false };
const file = (sha256: string, name: string, more: Partial<Attachment> = {}): Attachment => ({ sha256, name, caption: "", picture: true, kind: "PNG", bytes: 2e6, width: 640, height: 380, in_box: false, framing: {}, ...more });
const entry = (id: string, name: string, attachments: Attachment[] = []) => ({
  id, type_id: "place", type_name: "Places", name, summary: "", calculated: [], body_md: "Text.", canon_status: "canon", canon_label: "Canon", attributes: "{}", dates_meta: "{}", dates_unread: [],
  linked_from: [], archived_links: [], box_caption: "", sources: "", author_notes: "", links: [], archived: false, own_version: true, aliases: [], tags: [], attachments,
});
const HARBOUR = () => [file("h", "harbour.png", { caption: "The harbour" }), file("p", "ledger.pdf", { picture: false, kind: "PDF", caption: "Tolls" }), file("m", "arms.png")];
let world: Record<string, ReturnType<typeof entry>>;
let saves: { seq: number; changed_at: string; changes: string[]; state: ReturnType<typeof entry> }[];
let hold: Promise<void> | undefined;
let refusal: unknown;
let gone: string[];
let unused: { file: string; name: string; kind: string; bytes: number; last_used_in: string | null; used_until: string | null }[];
const keepSave = (id: string, changes: string[]) => id === "carrow" && saves.unshift({ seq: saves.length + 1, changed_at: new Date().toISOString(), changes, state: world[id] });

beforeEach(() => {
  localStorage.clear();
  tell = [];
  hold = refusal = undefined;
  gone = [];
  unused = [];
  world = { carrow: entry("carrow", "Carrowmere", HARBOUR()), salt: entry("salt", "Saltmarch") };
  saves = [{ seq: 1, changed_at: "2026-01-01T00:00:00Z", changes: ["Created"], state: world.carrow }];
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: Record<string, unknown> | Uint8Array = {}) => {
    if (cmd === "attach") {
      const [id, name] = JSON.parse(new TextDecoder().decode(args as Uint8Array).split("\n")[0]) as string[];
      await hold;
      if (/exe$/.test(name)) throw { kind: "Refused", message: "Programs can't be attached" };
      world[id] = { ...world[id], attachments: [...world[id].attachments, file(name, name, { picture: /png$/.test(name) })] };
      keepSave(id, ["Pictures and files"]);
      return { sha256: name, list: world[id].attachments };
    }
    const a = args as { id: string; list: AttachmentEdit[]; seq: number; files: string[]; patch: object };
    if (cmd === "set_attachments") {
      if (refusal) throw refusal;
      world[a.id] = { ...world[a.id], attachments: a.list.map((x) => ({ ...world[a.id].attachments.find((y) => y.sha256 === x.sha256)!, ...x })) };
      keepSave(a.id, ["Pictures and files"]);
      return world[a.id].attachments;
    }
    if (cmd === "restore_revision") {
      world.carrow = saves.find((s) => s.seq === a.seq)!.state;
      keepSave("carrow", ["Pictures and files"]);
      return { entry: world.carrow, problems: [], relationships_changed: false, files_gone: gone };
    }
    if (cmd === "update_entry" && refusal) throw refusal;
    if (cmd === "update_entry") return { entry: (world[a.id] = { ...world[a.id], ...a.patch }), problems: [] };
    if (cmd === "delete_unused_files") {
      if (refusal) throw refusal;
      unused = unused.filter((f) => !a.files.includes(f.file));
    }
    return {
      list_universes: [], list_timelines: [{ id: "canon", name: "Canon", parent_id: null }], list_categories: [{ type_id: "place", key: "place", name: "Places", count: 2 }],
      list_entries: Object.values(world), get_entry: world[a.id], list_pictures: {}, calendar_year_days: 365, save_copy: "C:/Downloads/harbour.png",
      entry_history: saves, past_entry: { ...saves[0].state, attachments: [{ sha256: "h", name: "harbour.png", caption: "Old words", in_box: false, framing: {}, gone: false }, { sha256: "z", name: "lost.png", caption: "", in_box: false, framing: {}, gone: true }] },
      unused_files: { count: unused.length, bytes: 7e6, files: unused },
    }[cmd];
  });
});
afterEach(cleanup);

const settle = (ms = 20) => act(async () => void (await new Promise((r) => setTimeout(r, ms))));
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const press = async (name: string | RegExp) => {
  const b = button(name);
  b.focus();
  fireEvent.click(b);
  await settle();
};
const page = () => document.querySelector<HTMLElement>(".page")!;
const calls = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);
const universe = async () => {
  render(<App />);
  await settle();
  act(() => tell.forEach((t) => t({ payload: { type: "UniverseOpened", ...vael } })));
  await settle();
};
const sidebar = () => within(screen.getByRole("navigation", { name: "Encyclopedia" }));
const openEntry = async (name: string) => {
  fireEvent.click(sidebar().getByRole("button", { name }));
  await settle();
};
const start = async (name = "Carrowmere") => {
  await universe();
  fireEvent.click(sidebar().getByRole("button", { name: /^Places/ }));
  await settle();
  await openEntry(name);
};
const png = (name: string) => new File(["x"], name, { type: "image/png" });
const bring = async (...files: File[]) => {
  fireEvent.change(screen.getByLabelText("Pictures and files to add"), { target: { files } });
  await settle();
};
const captions = () => [...document.querySelectorAll(".gallery li")].map((li) => li.querySelector("p")?.textContent ?? li.querySelector("textarea")?.value ?? "");
const looks = () => [...document.querySelectorAll(".look")].map((b) => b.getAttribute("aria-label"));
const menu = (on: Element) => (fireEvent.contextMenu(on), screen.getAllByRole("menuitem").map((i) => i.childNodes[2]?.textContent ?? i.textContent!.trim()));

test("reading_shows_pictures_then_files_and_the_details_count_them_and_jump", async () => {
  await start();
  expect(looks()).toEqual(["View large: The harbour", "View large: arms.png"]);
  expect(captions()).toEqual(["The harbour", ""]);
  const files = within(screen.getByRole("region", { name: "Files" }));
  expect(files.getByText("ledger.pdf")).toBeTruthy();
  expect(files.getByText("PDF")).toBeTruthy();
  expect(files.getByText("2.0 MB")).toBeTruthy();
  const details = within(screen.getByRole("complementary", { name: "Details" }));
  fireEvent.click(details.getByRole("button", { name: "2 pictures" }));
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Pictures" }));
  fireEvent.click(details.getByRole("button", { name: "1 file" }));
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Files" }));
  await press("Save a copy of ledger.pdf");
  expect(calls("save_copy")).toEqual([{ id: "carrow", sha256: "p" }]);
  expect(screen.getByText("Saved a copy: C:/Downloads/harbour.png")).toBeTruthy();
});

test("an_entry_without_any_reads_as_before", async () => {
  await start("Saltmarch");
  expect(document.querySelector(".kept, .landing, .notes")).toBeNull();
  expect(screen.queryByText("Kept with it")).toBeNull();
});

test("the_large_view_goes_on_with_the_arrow_keys_and_gives_the_focus_back", async () => {
  await start();
  const opener = button("View large: The harbour");
  await press("View large: The harbour");
  const dialog = () => screen.getByRole("dialog");
  expect(dialog().contains(document.activeElement)).toBe(true);
  fireEvent.keyDown(dialog(), { key: "ArrowLeft" });
  expect(dialog().getAttribute("aria-label")).toBe("The harbour");
  fireEvent.keyDown(dialog(), { key: "ArrowRight" });
  expect(dialog().getAttribute("aria-label")).toBe("arms.png");
  expect(within(dialog()).getByText("2 of 2")).toBeTruthy();
  fireEvent.keyDown(dialog(), { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(document.activeElement).toBe(opener);
});

test("the_menus_list_everything_that_can_be_done", async () => {
  await start();
  const picture = ["View large", "Save a copy", "Show in the fact box", "Edit caption", "Place in the text", "Use as the entry's picture", "Use as background", "Move earlier", "Move later", "Remove from this entry"];
  expect(menu(button("View large: The harbour"))).toEqual(picture);
  expect(screen.getByRole("menuitem", { name: /Move earlier/ }).getAttribute("aria-disabled")).toBe("true");
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  expect(menu(button("Save a copy of ledger.pdf"))).toEqual(picture.filter((x) => !/large|fact box|in the text|entry's picture|background/.test(x)));
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  menu(button("View large: arms.png"));
  await act(async () => void fireEvent.click(screen.getByRole("menuitem", { name: "Use as the entry's picture" })));
  expect(calls("use_as_picture")).toEqual([{ owner: "entry:carrow", sha256: "m" }]);
  // Over the large view, inside it.
  await press("View large: arms.png");
  expect(menu(screen.getByRole("dialog"))).toEqual(picture.slice(1));
  expect(screen.getByRole("dialog").contains(screen.getByRole("menu"))).toBe(true);
});

test("an_archived_entry_only_shows_them", async () => {
  world.carrow = { ...world.carrow, archived: true };
  await start();
  expect(menu(button("View large: The harbour"))).toEqual(["View large", "Save a copy"]);
});

test("edit_caption_from_reading_opens_editing_at_that_caption", async () => {
  await start();
  menu(button("View large: arms.png"));
  fireEvent.click(screen.getByRole("menuitem", { name: "Edit caption" }));
  await settle();
  const box = screen.getByLabelText("Caption of arms.png");
  expect(document.activeElement).toBe(box);
  // Text boxes keep their own menu.
  expect(fireEvent.contextMenu(box)).toBe(true);
  fireEvent.change(box, { target: { value: "Arms" } });
  fireEvent.blur(box);
  await settle();
  expect(world.carrow.attachments.map((a) => a.caption)).toEqual(["The harbour", "Tolls", "Arms"]);
  expect(document.querySelector(".save-status")!.textContent).toBe("Saved");
});

test("the_keyboard_changes_the_order_and_the_focus_goes_along", async () => {
  await start();
  await press("Edit");
  const arms = button("View large: arms.png");
  arms.focus();
  fireEvent.keyDown(arms, { key: "ArrowLeft", ctrlKey: true });
  await settle();
  expect(looks()).toEqual(["View large: arms.png", "View large: The harbour"]);
  expect(document.activeElement).toBe(button("View large: arms.png"));
  expect(screen.getByText("arms.png is now 1 of 2")).toBeTruthy();
  fireEvent.keyDown(screen.getByLabelText("Caption of arms.png"), { key: "ArrowRight", ctrlKey: true });
  expect(looks()[0]).toBe("View large: arms.png");
  await settle(600);
  expect(world.carrow.attachments.map((a) => a.sha256)).toEqual(["m", "h", "p"]);
});

test("removing_offers_undo_which_brings_it_back", async () => {
  await start();
  await press("Edit");
  await press("Remove harbour.png");
  expect(looks()).toEqual(["View large: arms.png"]);
  expect(document.activeElement).toBe(button("View large: arms.png"));
  await settle(700);
  const toast = screen.getByText("Removed: The harbour").closest("p")!;
  fireEvent.click(within(toast).getByRole("button", { name: "Undo" }));
  await settle(700);
  expect(looks()).toEqual(["View large: The harbour", "View large: arms.png"]);
  expect(screen.getByText("Undone: Pictures and files")).toBeTruthy();
});

test("what_an_undo_could_not_bring_back_is_told_until_it_is_closed", async () => {
  await start();
  await press("Edit");
  await press("Remove harbour.png");
  await settle(700);
  gone = ["harbour.png"];
  fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
  await settle(700);
  expect(screen.getByRole("alert").textContent).toBe("harbour.png was deleted for good, so it could not come back.");
  fireEvent.click(within(screen.getByRole("alert")).getByRole("button", { name: "Close" }));
  expect(screen.queryByRole("alert")).toBeNull();
});

test("several_are_added_one_after_another_and_the_refused_one_is_named", async () => {
  await start();
  await press("Edit");
  let go = () => {};
  hold = new Promise((r) => (go = r));
  await bring(png("ferry.png"), new File(["x"], "setup.exe"), png("quay.png"));
  expect(screen.getByText("ferry.png").textContent).toContain("Being stored…");
  expect(screen.getByText("quay.png").textContent).toContain("Waiting…");
  expect(document.querySelector(".save-status")!.textContent).toBe("Saving…");
  // Undo has to wait, and says so.
  fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
  await settle();
  expect(screen.getByText(/Files are still being stored/)).toBeTruthy();
  expect(calls("restore_revision")).toEqual([]);
  await act(async () => go());
  await settle();
  expect(looks().slice(2)).toEqual(["View large: ferry.png", "View large: quay.png"]);
  expect(screen.getByRole("alert").textContent).toBe("setup.exe was not added. Programs can't be attached.The other 2 files were added.");
});

test("another_entry_opened_while_a_file_is_stored_shows_only_its_own", async () => {
  await start();
  await press("Edit");
  let go = () => {};
  hold = new Promise((r) => (go = r));
  await bring(png("ferry.png"), new File(["x"], "setup.exe"));
  await openEntry("Saltmarch");
  expect(page().getAttribute("aria-label")).toBe("Saltmarch");
  expect(document.querySelector(".kept")).toBeNull();
  await act(async () => go());
  await settle();
  expect(document.querySelector(".kept, .notes")).toBeNull();
  expect(screen.getByText("setup.exe was not added to Carrowmere. Open it to see why.")).toBeTruthy();
  await openEntry("Carrowmere");
  expect(looks()).toContain("View large: ferry.png");
  expect(screen.getByRole("alert").textContent).toContain("setup.exe was not added");
});

test("a_caption_that_is_not_saved_says_so_and_stays", async () => {
  await start();
  await press("Edit");
  refusal = { kind: "Refused", message: "The disk is full" };
  const box = screen.getByLabelText<HTMLTextAreaElement>("Caption of arms.png");
  fireEvent.change(box, { target: { value: "Arms" } });
  fireEvent.blur(box);
  await settle();
  expect(box.value).toBe("Arms");
  expect(document.querySelector(".save-status")!.textContent).toBe("Couldn't save: The disk is full");
  refusal = undefined;
  await press("Try again");
  expect(screen.queryByRole("alert")).toBeNull();
  expect(world.carrow.attachments[2].caption).toBe("Arms");
});

const drag = (types: string[], files: File[] = []) => ({ types, files, dropEffect: "copy", getData: () => "" });
test("files_are_taken_anywhere_on_the_page_but_only_while_editing", async () => {
  await start();
  const held = drag(["Files"], [png("ferry.png")]);
  expect(fireEvent.dragOver(page(), { dataTransfer: held })).toBe(false);
  expect(held.dropEffect).toBe("none");
  expect(fireEvent.drop(page(), { dataTransfer: held })).toBe(false);
  expect(calls("attach")).toEqual([]);
  await press("Edit");
  // Over the text too, whose editor must not see it; the sidebar still takes none.
  const text = document.querySelector(".doc")!;
  const seen = vi.fn();
  text.addEventListener("drop", seen);
  fireEvent.dragOver(text, { dataTransfer: held });
  expect(held.dropEffect).toBe("copy");
  expect(page().classList.contains("taking")).toBe(true);
  fireEvent.dragLeave(page(), { relatedTarget: document.body });
  expect(page().classList.contains("taking")).toBe(false);
  fireEvent.dragOver(text, { dataTransfer: held });
  fireEvent.drop(sidebar().getByRole("button", { name: "Saltmarch" }), { dataTransfer: held });
  expect(calls("attach")).toEqual([]);
  expect(fireEvent.drop(text, { dataTransfer: held })).toBe(false);
  await settle();
  expect(seen).not.toHaveBeenCalled();
  expect(calls("attach").length).toBe(1);
  expect(page().classList.contains("taking")).toBe(false);
  // Text and links dropped into the text are the editor's.
  fireEvent.drop(text, { dataTransfer: drag(["text/plain"]) });
  expect(seen).toHaveBeenCalledTimes(1);
  await press("Done");
  fireEvent.drop(page(), { dataTransfer: held });
  await settle();
  expect(calls("attach").length).toBe(1);
});

test("a_picture_is_pasted_only_when_the_clipboard_holds_no_text", async () => {
  await start();
  await press("Edit");
  const paste = (text: string, files: File[]) => {
    const e = createEvent.paste(bodyEditor().view.dom, { clipboardData: { files, types: [], items: [], getData: (t: string) => (t === "text/plain" ? text : "") } });
    fireEvent(bodyEditor().view.dom, e);
    return settle();
  };
  await paste("from Word", [png("look.png")]);
  expect(calls("attach")).toEqual([]);
  expect(bodyEditor().getText()).toContain("from Word");
  await paste("", [png("shot.png")]);
  expect(calls("attach").length).toBe(1);
  expect(looks()).toContain("View large: shot.png");
});

test("closing_the_window_waits_for_a_caption_but_not_for_ever", async () => {
  await start();
  await press("Edit");
  fireEvent.change(screen.getByLabelText("Caption of arms.png"), { target: { value: "Arms" } });
  await act(async () => askClose());
  await settle();
  expect(world.carrow.attachments[2].caption).toBe("Arms");
  expect(calls("finish_close").length).toBe(1);
  expect(calls("hold_close").length).toBe(0);
});

test("closing_the_window_or_the_universe_waits_for_files_that_are_being_stored", async () => {
  await start();
  await press("Edit");
  let go = () => {};
  hold = new Promise((r) => (go = r));
  await bring(png("ferry.png"), png("quay.png"));
  await act(async () => askClose());
  await settle(4200);
  expect(calls("hold_close").length).toBe(1);
  expect(screen.getByText("Going on once the files are stored…")).toBeTruthy();
  expect(calls("finish_close").length).toBe(0);
  // The universe goes with the window.
  await press(/^Close universe/);
  await act(async () => go());
  await settle(50);
  expect(world.carrow.attachments.length).toBe(5);
  expect(calls("finish_close").length).toBe(1);
  expect(calls("close_universe").length).toBe(0);
}, 10000);

test("closing_the_window_while_the_universe_waits_to_close_closes_both", async () => {
  await start();
  await press("Edit");
  let go = () => {};
  hold = new Promise((r) => (go = r));
  await bring(png("ferry.png"));
  await press(/^Close universe/);
  await act(async () => askClose());
  expect(calls("hold_close").length).toBe(1);
  expect(calls("finish_close").length).toBe(0);
  await act(async () => go());
  await settle(50);
  expect(world.carrow.attachments.length).toBe(4);
  expect(calls("finish_close").length).toBe(1);
});

test("with_no_universe_open_the_window_closes_at_once", async () => {
  render(<App />);
  await settle();
  act(() => askClose());
  expect(calls("finish_close").length).toBe(1);
});

test.each(["caption", "text"])("a_%s_that_is_refused_keeps_the_window_open_the_first_time", async (what) => {
  await start();
  await press("Edit");
  refusal = { kind: "Refused", message: "Not that" };
  if (what === "caption") fireEvent.change(screen.getByLabelText("Caption of arms.png"), { target: { value: "Arms" } });
  else act(() => void bodyEditor().commands.insertContentAt(1, "Late. "));
  await act(async () => askClose());
  await settle(50);
  expect(calls("cancel_close").length).toBe(1);
  expect(calls("finish_close").length).toBe(0);
  expect(screen.getByText("Not everything in Carrowmere could be saved. Close again to go ahead without it.")).toBeTruthy();
  await act(async () => askClose());
  await settle(50);
  expect(calls("cancel_close").length).toBe(1);
  expect(calls("finish_close").length).toBe(1);
});

/** Begins a kind of relationship that is not applied. */
const newKind = async () => {
  await press("New kind of relationship");
  await press(/^Start from nothing/);
  fireEvent.change(screen.getByLabelText("Name of this kind"), { target: { value: "Oath" } });
};
const discard = async () => {
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: /^Discard/ }));
  await settle();
};

test("closing_the_window_asks_about_what_is_not_applied_and_can_be_called_off", async () => {
  await universe();
  await newKind();
  await act(async () => askClose());
  expect(calls("hold_close").length).toBe(1);
  // Once more on the window's own button: the question stays.
  await act(async () => askClose());
  await settle(50);
  expect(screen.getAllByRole("dialog").length).toBe(1);
  expect(calls("finish_close").length + calls("cancel_close").length).toBe(0);
  await press("Keep editing");
  expect(calls("cancel_close").length).toBe(1);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.getByLabelText<HTMLInputElement>("Name of this kind").value).toBe("Oath");
  await act(async () => askClose());
  await discard();
  await settle(50);
  expect(calls("finish_close").length).toBe(1);
  expect(calls("cancel_close").length).toBe(1);
});

test("the_universe_can_still_be_closed_after_its_question_was_answered_with_keep", async () => {
  await universe();
  await newKind();
  await press("Close universe");
  await press("Keep editing");
  expect(calls("cancel_close").length).toBe(0);
  await press("Close universe");
  await discard();
  expect(calls("close_universe").length).toBe(1);
});

test("the_core_hears_that_the_page_lives_while_the_question_is_open", async () => {
  await universe();
  await newKind();
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
  try {
    await act(async () => askClose());
    act(() => void vi.advanceTimersByTime(180_000));
    expect(calls("hold_close").length).toBe(4);
    await press("Keep editing");
    act(() => void vi.advanceTimersByTime(180_000));
    expect(calls("hold_close").length).toBe(4);
  } finally {
    vi.useRealTimers();
  }
});

test("a_kind_begun_while_a_file_is_stored_is_asked_about_too", async () => {
  await start();
  await press("Edit");
  let go = () => {};
  hold = new Promise((r) => (go = r));
  await bring(png("ferry.png"));
  await act(async () => askClose());
  await newKind();
  await act(async () => go());
  await settle(50);
  expect(calls("finish_close").length).toBe(0);
  await discard();
  await settle(50);
  expect(calls("finish_close").length).toBe(1);
  expect(world.carrow.attachments.length).toBe(4);
});

// Both ways of closing: what is written while the app waits for a file must not be lost.
test.each(["the window", "the universe"])("what_is_typed_while_closing_%s_waits_for_a_file_is_saved", async (what) => {
  await start();
  await press("Edit");
  let go = () => {};
  hold = new Promise((r) => (go = r));
  await bring(png("ferry.png"));
  if (what === "the window") await act(async () => askClose());
  else await press(/^Close universe/);
  fireEvent.change(screen.getByLabelText("Caption of arms.png"), { target: { value: "Arms" } });
  act(() => void bodyEditor().commands.insertContentAt(1, "Late. "));
  const name = screen.getByLabelText("Name");
  name.focus();
  fireEvent.change(name, { target: { value: "Carrow" } });
  await act(async () => go());
  await settle(100);
  expect(world.carrow.name).toBe("Carrow");
  expect(world.carrow.body_md).toContain("Late.");
  expect(world.carrow.attachments.find((a) => a.sha256 === "m")!.caption).toBe("Arms");
  expect(calls(what === "the window" ? "finish_close" : "close_universe").length).toBe(1);
});

test("closing_the_universe_twice_while_it_waits_closes_it_once", async () => {
  await start();
  await press("Edit");
  let go = () => {};
  hold = new Promise((r) => (go = r));
  await bring(png("ferry.png"));
  await press(/^Close universe/);
  await press(/^Close universe/);
  await act(async () => go());
  await settle(50);
  expect(calls("close_universe").length).toBe(1);
});

test.each(["caption", "text"])("a_%s_that_is_refused_keeps_the_universe_open_the_first_time", async (what) => {
  await start();
  await press("Edit");
  refusal = { kind: "Refused", message: "Not that" };
  if (what === "caption") fireEvent.change(screen.getByLabelText("Caption of arms.png"), { target: { value: "Arms" } });
  else act(() => void bodyEditor().commands.insertContentAt(1, "Late. "));
  await press(/^Close universe/);
  expect(calls("close_universe").length).toBe(0);
  expect(document.querySelector(".save-status")!.textContent).toBe("Couldn't save: Not that");
  expect(screen.getByText("Not everything in Carrowmere could be saved. Close again to go ahead without it.")).toBeTruthy();
  await press(/^Close universe/);
  expect(calls("close_universe").length).toBe(1);
});

test("the_large_view_keeps_the_focus_and_says_what_was_done_in_it", async () => {
  await start();
  await press("View large: The harbour");
  const dialog = screen.getByRole("dialog");
  const choose = async (name: RegExp) => {
    fireEvent.contextMenu(dialog);
    fireEvent.click(screen.getByRole("menuitem", { name }));
    await settle();
    expect(dialog.contains(document.activeElement)).toBe(true);
  };
  await choose(/Move later/);
  expect(within(dialog).getByText("The harbour is now 2 of 2")).toBeTruthy();
  await choose(/Save a copy/);
  expect(within(dialog).getByText("Saved a copy: C:/Downloads/harbour.png")).toBeTruthy();
  expect(document.querySelector(".toast")!.textContent).toContain("Saved a copy");
  const core = invoke.getMockImplementation()!;
  invoke.mockImplementation(async (cmd: string, args: never) => {
    if (cmd === "save_copy") throw { kind: "Io", message: "The disk is full" };
    return core(cmd, args);
  });
  await choose(/Save a copy/);
  expect(within(dialog).getByText("The disk is full")).toBeTruthy();
  expect(document.querySelector(".toast")!.textContent).toContain("The disk is full");
  await choose(/Remove from this entry/);
  await settle(700);
  expect(within(dialog).getByText("Removed: The harbour")).toBeTruthy();
  fireEvent.click(within(document.querySelector<HTMLElement>(".toast")!).getByRole("button", { name: "Undo" }));
  expect(dialog.contains(document.activeElement)).toBe(true);
  await settle(700);
  expect(world.carrow.attachments.length).toBe(3);
});

test("the_toast_lies_above_a_dialog", () => {
  const layer = (rule: string) => Number(new RegExp(`\\n\\${rule} \\{[^}]*z-index: (\\d+)`).exec(css)![1]);
  expect(layer(".toast")).toBeGreaterThan(layer(".dialog-backdrop"));
});

test("a_click_that_closes_the_menu_does_not_close_the_large_view_too", async () => {
  await start();
  await press("View large: The harbour");
  const beside = document.querySelector(".viewer-picture")!;
  const click = () => {
    fireEvent.mouseDown(beside);
    act(() => (document.activeElement as HTMLElement).blur());
    fireEvent.click(beside);
  };
  fireEvent.contextMenu(screen.getByRole("dialog"));
  click();
  expect(screen.queryByRole("menu")).toBeNull();
  expect(screen.getByRole("dialog")).toBeTruthy();
  click();
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("a_file_added_after_a_move_is_said", async () => {
  await start();
  await press("Edit");
  fireEvent.keyDown(button("View large: arms.png"), { key: "ArrowLeft", ctrlKey: true });
  await settle();
  await bring(png("ferry.png"));
  expect(screen.queryByText("arms.png is now 1 of 2")).toBeNull();
  expect(screen.getByText("1 file was added")).toBeTruthy();
});

test("a_picture_is_pasted_wherever_the_focus_is_but_not_in_a_box_or_a_dialog", async () => {
  await start();
  const paste = async (on: Element, name: string) => {
    fireEvent.paste(on, { clipboardData: { files: [png(name)], types: [], items: [], getData: () => "" } });
    await settle();
  };
  await paste(document.body, "reading.png");
  await press("Edit");
  await paste(document.body, "body.png");
  const details = screen.getByRole("complementary", { name: "Details" });
  await paste(within(details).getByRole("button", { name: /pictures$/ }), "details.png");
  await paste(within(details).getAllByRole("textbox")[0], "box.png");
  await paste(screen.getByLabelText("Name"), "name.png");
  await press("View large: arms.png");
  await paste(screen.getByRole("dialog"), "dialog.png");
  expect(world.carrow.attachments.slice(3).map((a) => a.name)).toEqual(["body.png", "details.png"]);
});

test("the_history_shows_the_change_and_what_is_gone_for_good", async () => {
  await start();
  await press("History");
  saves = [{ ...saves[0], seq: 2, changes: ["Pictures and files"] }, saves[0]];
  fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
  await press("History");
  const row = screen.getByRole("rowheader", { name: "Pictures and files" }).closest("tr")!;
  expect([...row.children].map((c) => c.textContent)).toEqual(["Pictures and files", "harbour.png (The harbour), ledger.pdf (Tolls), arms.png", "harbour.png (Old words)"]);
  expect(screen.getByText("Deleted for good since, so restoring can't bring back: lost.png")).toBeTruthy();
  gone = ["lost.png"];
  await press(/Restore this version/);
  expect(screen.getByRole("alert").textContent).toContain("lost.png was deleted for good");
});

test("unused_files_say_where_they_were_and_only_the_picked_ones_are_deleted_after_a_question", async () => {
  unused = [
    { file: "aa.png", name: "blurred.png", kind: "PNG", bytes: 2e6, last_used_in: "Saltmarch", used_until: "2026-12-09T10:00:00Z" },
    { file: "bb.bin", name: "draft.pdf", kind: "PDF", bytes: 5e6, last_used_in: null, used_until: null },
    { file: "cc.tmp", name: "cc.tmp", kind: "", bytes: 1e6, last_used_in: null, used_until: null },
  ];
  await universe();
  const list = within(screen.getByRole("region", { name: "Unused files" }));
  expect(list.getByText(/^Last used in Saltmarch, until .*2026/)).toBeTruthy();
  expect(list.getByText("Unfinished copy")).toBeTruthy();
  expect(menu(list.getByText("blurred.png"))).toEqual(["View large", "Delete…"]);
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  await press("Delete…");
  expect(screen.queryByRole("dialog")).toBeNull();
  fireEvent.click(list.getByLabelText("Pick draft.pdf"));
  fireEvent.click(list.getByLabelText("Pick Unfinished copy"));
  await press("Delete 2 files…");
  const ask = within(screen.getByRole("dialog", { name: "Delete 2 files for good?" }));
  expect(ask.getByText(/can't be undone/)).toBeTruthy();
  expect(document.activeElement?.textContent).toBe("Cancel");
  refusal = { kind: "Refused", message: "A backup is being made" };
  await press("Delete");
  expect(ask.getByRole("alert").textContent).toBe("A backup is being made");
  refusal = undefined;
  await press("Delete");
  await settle();
  expect(calls("delete_unused_files").at(-1)).toEqual({ files: ["bb.bin", "cc.tmp"] });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(list.queryByText("draft.pdf")).toBeNull();
  expect(list.getByText("Deleted 2 files (6.0 MB).")).toBeTruthy();
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Unused files" }));
});
