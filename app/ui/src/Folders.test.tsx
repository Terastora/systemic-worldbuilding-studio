import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { Profiler } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "./App";
import type { Filing } from "./bindings/Filing";
import Workspace from "./Workspace";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 7, created_at: "2026-12-21T00:00:00Z", archived: false };

type F = { id: string; name: string; parent_id: string | null };
let folders: F[];
let names: Record<string, string>;
let filed: Record<string, string | null>;
/** The entries the "alt" timeline lacks. */
let notInAlt: string[];
/** Answers to hold back, by command. */
let held: Record<string, (() => void)[]>;
let hold: string | null;

const lives = (timeline: string) => Object.keys(names).filter((id) => timeline !== "alt" || !notInAlt.includes(id));
const summary = (id: string) => ({ id, name: names[id], summary: "", aliases: [] });
const inside = (id: string): string[] => [id, ...folders.filter((f) => f.parent_id === id).flatMap((f) => inside(f.id))];
const byName = (a: string, b: string) => a.localeCompare(b, "en", { numeric: true });
const refuse = (message: string, kind = "Refused") => Promise.reject({ kind, message });

/** A change as the core describes it, and its application: enough of folders.rs to undo. */
function apply(f: Filing): Filing {
  for (const c of f.folders) {
    folders = folders.filter((x) => x.id !== c.id);
    if (c.after) folders.push({ id: c.id, ...c.after });
  }
  for (const e of f.entries) filed[e.id] = e.after;
  return f;
}
const change = (id: string, after: F | null) => {
  const before = folders.find((f) => f.id === id);
  return { id, before: before ? { name: before.name, parent_id: before.parent_id } : null, after: after && { name: after.name, parent_id: after.parent_id } };
};
let made = 0;

function answer(cmd: string, a: any): unknown {
  const timeline = a?.timeline ?? "canon";
  switch (cmd) {
    case "list_timelines":
      return [{ id: "canon", name: "Canon", parent_id: null }, { id: "alt", name: "Alt", parent_id: "canon" }];
    case "list_categories":
      return [{ type_id: "person", key: "person", name: "People", count: lives(timeline).length }];
    case "list_entries":
      return lives(timeline).map(summary);
    case "get_entry":
      return names[a.id] ? { ...summary(a.id), type_id: "person", type_name: "People", calculated: [], body_md: "", canon_status: "canon", canon_label: "Canon", attributes: "{}", dates_meta: "{}", dates_unread: [], linked_from: [], archived_links: [], box_caption: "", sources: "", author_notes: "", links: [], archived: false, own_version: true, tags: [] } : null;
    case "create_entry":
      names.new = a.name;
      return { ...(answer("get_entry", { id: "new" }) as object) };
    case "archive_entry":
      delete names[a.id];
      return null;
    case "folders": {
      const here = lives(timeline);
      return {
        folders: [...folders].sort((x, y) => byName(x.name, y.name)).map((f) => ({ ...f, count: here.filter((id) => inside(f.id).includes(filed[id]!)).length })),
        unfiled: here.filter((id) => !filed[id]).length,
      };
    }
    case "folder_entries":
      return lives(timeline).filter((id) => (filed[id] ?? null) === a.folder).map(summary).sort((x, y) => byName(x.name, y.name));
    case "filter_filed": {
      const has = (s: string) => s.toLowerCase().includes(a.text.trim().toLowerCase());
      const found = lives(timeline).filter((id) => has(names[id]));
      return { folders: folders.filter((f) => has(f.name)).map((f) => f.id), entries: found.slice(0, 200).map((id) => ({ entry: summary(id), folder_id: filed[id] ?? null })), more: found.length > 200 };
    }
    case "create_folder": {
      if (!a.name.trim()) return refuse("a folder needs a name");
      if (folders.some((f) => f.parent_id === a.parent && f.name.toLowerCase() === a.name.toLowerCase())) return refuse(`there is already a folder named ${a.name} there`);
      const id = `new${++made}`;
      return apply({ folders: [change(id, { id, name: a.name, parent_id: a.parent })], entries: [] });
    }
    case "rename_folder": {
      const now = folders.find((f) => f.id === a.id)!;
      if (folders.some((f) => f.id !== a.id && f.parent_id === now.parent_id && f.name.toLowerCase() === a.name.toLowerCase())) return refuse(`there is already a folder named ${a.name} there`);
      return apply({ folders: now.name === a.name ? [] : [change(a.id, { ...now, name: a.name })], entries: [] });
    }
    case "move_to_folder":
      return apply({
        folders: a.folders.map((id: string) => change(id, { ...folders.find((f) => f.id === id)!, parent_id: a.to })),
        entries: a.entries.filter((id: string) => (filed[id] ?? null) !== a.to).map((id: string) => ({ id, before: filed[id] ?? null, after: a.to })),
      });
    case "delete_folder": {
      const up = folders.find((f) => f.id === a.id)!.parent_id;
      return apply({
        folders: [...folders.filter((f) => f.parent_id === a.id).map((f) => change(f.id, { ...f, parent_id: up })), change(a.id, null)],
        entries: Object.keys(filed).filter((id) => filed[id] === a.id).map((id) => ({ id, before: a.id, after: up })),
      });
    }
    case "undo_filing": {
      const f = a.filing as Filing;
      if (f.entries.some((e) => (filed[e.id] ?? null) !== e.after)) return refuse("the folders have changed in the meantime, so nothing was done", "Stale");
      return apply({ folders: f.folders.map((c) => ({ id: c.id, before: c.after, after: c.before })), entries: f.entries.map((e) => ({ id: e.id, before: e.after, after: e.before })) });
    }
    case "list_archived":
      return [];
    default:
      return undefined;
  }
}

beforeEach(() => {
  localStorage.clear();
  made = 0;
  folders = [
    { id: "crown", name: "The Crown", parent_id: null },
    { id: "claim", name: "Claimants", parent_id: "crown" },
    { id: "river", name: "The river country", parent_id: null },
  ];
  names = { robin: "Robin Vail", orren: "House Orren", ford: "Vailford", hob: "Hob Miller" };
  filed = { robin: "claim", orren: "crown", ford: "river" };
  notInAlt = [];
  held = {};
  hold = null;
  invoke.mockReset();
  invoke.mockImplementation((cmd: string, args: unknown) => {
    const result = answer(cmd, args);
    if (cmd !== hold) return Promise.resolve(result);
    // A refusal that is held back is nobody's yet.
    (result as Promise<unknown> | undefined)?.catch?.(() => {});
    return new Promise((done) => (held[cmd] ??= []).push(() => done(result)));
  });
});
afterEach(() => {
  cleanup();
  Reflect.deleteProperty(window, "matchMedia");
});

const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 20))));
const sidebar = () => screen.getByRole("navigation", { name: "Encyclopedia" });
const row = (name: string | RegExp) => within(sidebar()).getByRole("button", { name });
const no = (name: string | RegExp) => expect(within(sidebar()).queryByRole("button", { name })).toBeNull();
const click = async (e: Element) => {
  (e as HTMLElement).focus();
  fireEvent.click(e);
  await settle();
};
const start = async () => {
  const view = render(<Workspace universe={vael} onClose={() => {}} />);
  await settle();
  return view;
};
const items = () => screen.getAllByRole("menuitem").map((i) => i.textContent!.replace("F2", "").trim());
const menu = async (on: Element) => {
  (on as HTMLElement).focus?.();
  fireEvent.contextMenu(on);
  await settle();
};
const pick = async (on: Element, item: string) => {
  await menu(on);
  await click(screen.getByRole("menuitem", { name: new RegExp(`^${item}`) }));
};
const key = async (k: string, on: Element = document.activeElement!, more = {}) => {
  fireEvent.keyDown(on, { key: k, ...more });
  await settle();
};
const ctrlZ = () => key("z", document.body, { ctrlKey: true });
const toast = () => document.querySelector(".toast");
const undoButton = () => toast() && within(toast() as HTMLElement).queryByRole("button", { name: "Undo" });
const nameBox = () => within(sidebar()).getByRole<HTMLInputElement>("textbox", { name: "Folder name" });
const type = async (text: string, then = "Enter") => {
  fireEvent.change(nameBox(), { target: { value: text } });
  await key(then, nameBox());
};
const choose = async (place: string | RegExp) => {
  fireEvent.click(screen.getByRole("option", { name: place }));
  await settle();
};

test("a universe without folders opens by type, one with folders by folder, and the choice is remembered", async () => {
  folders = [];
  const first = await start();
  expect(row("Types").getAttribute("aria-pressed")).toBe("true");
  expect(row(/^People/)).toBeTruthy();
  await click(row("Folders"));
  expect(row(/^Not in a folder/)).toBeTruthy();
  first.unmount();
  folders = [{ id: "crown", name: "The Crown", parent_id: null }];
  localStorage.clear();
  const second = await start();
  expect(row("Folders").getAttribute("aria-pressed")).toBe("true");
  await click(row("Types"));
  second.unmount();
  await start();
  expect(row("Types").getAttribute("aria-pressed")).toBe("true");
});

test("folders start closed, load when opened, and Not in a folder stands last", async () => {
  await start();
  const rows = () => [...sidebar().querySelectorAll("[data-row]")].map((r) => r.textContent!.trim());
  expect(rows()).toEqual(["The Crown 2", "The river country 1", "Not in a folder 1"]);
  expect(invoke).not.toHaveBeenCalledWith("folder_entries", expect.anything());
  await click(row(/^The Crown/));
  expect(rows()).toEqual(["The Crown 2", "Claimants 1", "House Orren", "The river country 1", "Not in a folder 1"]);
  await click(row(/^Not in a folder/));
  expect(row("Hob Miller")).toBeTruthy();
  await click(row("Hob Miller"));
  expect(row("Hob Miller").getAttribute("aria-current")).toBe("page");
});

test("10000 entries without a folder show 200 at a time", async () => {
  for (let i = 0; i < 10000; i++) names[`n${i}`] = `Entry ${i}`;
  await start();
  await click(row(/^Not in a folder/));
  const leaves = () => sidebar().querySelectorAll(".leaf").length;
  expect(leaves()).toBe(200);
  await click(row("Show 200 more"));
  expect(leaves()).toBe(400);
});

test("arrows open, close and move", async () => {
  await start();
  row(/^The Crown/).focus();
  await key("ArrowRight");
  expect(row(/^The Crown/).getAttribute("aria-expanded")).toBe("true");
  await key("ArrowRight");
  expect(document.activeElement).toBe(row(/^Claimants/));
  await key("ArrowDown");
  expect(document.activeElement).toBe(row("House Orren"));
  await key("ArrowLeft");
  expect(document.activeElement).toBe(row(/^The Crown/));
  await key("ArrowLeft");
  expect(row(/^The Crown/).getAttribute("aria-expanded")).toBe("false");
});

test("the filter asks the core and shows matches inside their folders", async () => {
  await start();
  fireEvent.change(within(sidebar()).getByLabelText("Filter entries"), { target: { value: "vail" } });
  await settle();
  expect(row("Robin Vail")).toBeTruthy();
  expect(row("Vailford")).toBeTruthy();
  expect(row(/^Claimants/).textContent).toBe("Claimants 1");
  no("House Orren");
  no(/^Not in a folder/);
  expect(invoke).not.toHaveBeenCalledWith("list_entries", expect.anything());
  // A folder's own name is found too, and can be opened.
  fireEvent.change(within(sidebar()).getByLabelText("Filter entries"), { target: { value: "river" } });
  await settle();
  await click(row(/^The river country/));
  expect(row("Vailford")).toBeTruthy();
});

test("right-click lists everything for an entry, a folder and empty space", async () => {
  await start();
  await click(row(/^The Crown/));
  await menu(row("House Orren"));
  expect(items()).toEqual(["Open", "Edit", "Show its ties", "Archive (can be restored)", "Move to folder…", "Take out of its folder", "Show in the list by type", "Choose a picture…", "Choose a background for this entry…"]);
  await key("Escape");
  await menu(row(/^The Crown/));
  expect(items()).toEqual(["New entry in this folder…", "New folder inside", "Rename", "Move to folder…", "Open everything inside", "Close all folders", "Delete folder, keep its entries"]);
  await key("Escape");
  expect(document.activeElement).toBe(row(/^The Crown/));
  await menu(sidebar());
  expect(items()).toContain("New folder");
  expect(items()).toContain("Close universe");
});

test("the dots open the same list", async () => {
  await start();
  await click(row("Actions for The Crown"));
  expect(items()).toContain("Rename");
});

test("Move to folder lists the places, moves, keeps the focus and offers undo", async () => {
  await start();
  await click(row(/^The Crown/));
  await click(row(/^Claimants/));
  await pick(row("Robin Vail"), "Move to folder…");
  const dialog = screen.getByRole("dialog", { name: "Move Robin Vail to…" });
  expect(within(dialog).getAllByRole("option").map((o) => o.textContent!.trim())).toEqual(["The Crown", "The river country", "Not in a folder", "New folder…"]);
  await choose("The river country");
  expect(filed.robin).toBe("river");
  expect(toast()!.textContent).toBe("Moved Robin Vail to The river country Undo");
  expect(document.activeElement).toBe(row("Robin Vail"));
  await click(undoButton()!);
  expect(filed.robin).toBe("claim");
  expect(toast()!.textContent).toBe("Undone: Moved Robin Vail to The river country");
});

test("Ctrl+Z takes back the folder change and Ctrl+Y does it again", async () => {
  await start();
  await click(row(/^The Crown/));
  await pick(row("House Orren"), "Take out of its folder");
  expect(filed.orren).toBeNull();
  await ctrlZ();
  expect(filed.orren).toBe("crown");
  await key("y", document.body, { ctrlKey: true });
  expect(filed.orren).toBeNull();
});

test("New folder in the move list makes it and moves there, undone as one", async () => {
  await start();
  await click(row(/^Not in a folder/));
  await pick(row("Hob Miller"), "Move to folder…");
  await choose("New folder…");
  await type("Commoners");
  expect(filed.hob).toBe("new1");
  await click(undoButton()!);
  expect(filed.hob).toBeNull();
  expect(folders.some((f) => f.id === "new1")).toBe(false);
});

test("a new folder is named in place; Enter keeps, Esc leaves", async () => {
  await start();
  await click(row("New folder"));
  expect(nameBox().value).toBe("New folder");
  await key("Escape", nameBox());
  expect(invoke).not.toHaveBeenCalledWith("create_folder", expect.anything());
  await pick(row(/^The Crown/), "New folder inside");
  await type("Heirs");
  expect(invoke).toHaveBeenCalledWith("create_folder", { name: "Heirs", parent: "crown" });
  expect(document.activeElement).toBe(row(/^Heirs/));
  expect(toast()!.textContent).toBe("Made folder Heirs Undo");
});

test("F2 renames, and a refusal is shown with the name still there", async () => {
  await start();
  row(/^The Crown/).focus();
  await key("F2");
  await type("The river country");
  expect(within(sidebar()).getByRole("alert").textContent).toBe("there is already a folder named The river country there");
  expect(nameBox().value).toBe("The river country");
  expect(toast()).toBeNull();
  await type("The Throne");
  expect(document.activeElement).toBe(row(/^The Throne/));
  expect(toast()!.textContent).toBe("Renamed The Crown to The Throne Undo");
});

test("an unchanged name shows no undo line", async () => {
  await start();
  row(/^The Crown/).focus();
  await key("F2");
  await key("Enter", nameBox());
  expect(toast()).toBeNull();
});

test("deleting a folder keeps its entries and puts the focus next to it", async () => {
  await start();
  await pick(row(/^The Crown/), "Delete folder");
  expect(filed.orren).toBeNull();
  expect(document.activeElement).toBe(row(/^The river country/));
  expect(toast()!.textContent).toBe("Deleted folder The Crown Undo");
});

test("an undo that no longer fits is refused and says why", async () => {
  await start();
  await pick(row(/^The Crown/), "Delete folder");
  filed.orren = "river";
  await ctrlZ();
  expect(screen.getByRole("alert").textContent).toBe("the folders have changed in the meantime, so nothing was done");
});

test("any other change takes the undo line away, and Ctrl+Z leaves the folders alone", async () => {
  await start();
  await click(row(/^The Crown/));
  await pick(row("House Orren"), "Move to folder…");
  await choose("The river country");
  expect(undoButton()).toBeTruthy();
  await click(row("Vailford"));
  expect(undoButton()).toBeTruthy(); // looking is no change
  await click(screen.getByRole("button", { name: "Archive" }));
  expect(undoButton()).toBeNull();
  invoke.mockClear();
  await ctrlZ();
  expect(invoke).not.toHaveBeenCalledWith("undo_filing", expect.anything());
});

test("an open entry's row moves with it, and a timeline without an entry doesn't show it", async () => {
  notInAlt = ["orren"];
  await start();
  await click(row(/^The Crown/));
  await click(row("House Orren"));
  await pick(row("House Orren"), "Move to folder…");
  await choose("The river country");
  expect(row("House Orren").getAttribute("data-filed")).toBe("river");
  expect(row("House Orren").getAttribute("aria-current")).toBe("page");
  fireEvent.change(screen.getByLabelText("Timeline"), { target: { value: "alt" } });
  await settle();
  no("House Orren");
  expect(row(/^The river country/).textContent).toBe("The river country 1");
});

test("a late answer for another timeline is dropped", async () => {
  notInAlt = ["orren"];
  await start();
  hold = "folder_entries";
  await click(row(/^The Crown/));
  hold = null;
  fireEvent.change(screen.getByLabelText("Timeline"), { target: { value: "alt" } });
  await settle();
  held.folder_entries.forEach((go) => go());
  await settle();
  no("House Orren");
});

test("new entry in a folder asks for the type and puts it there", async () => {
  await start();
  await pick(row(/^The Crown/), "New entry in this folder…");
  await choose("People");
  expect(invoke).toHaveBeenCalledWith("create_entry", { typeId: "person", timeline: "canon", name: "Untitled entry" });
  expect(filed.new).toBe("crown");
  expect(undoButton()).toBeNull();
});

test("Show in the list by type goes to the row there", async () => {
  await start();
  await click(row(/^The Crown/));
  await pick(row("House Orren"), "Show in the list by type");
  expect(row("Types").getAttribute("aria-pressed")).toBe("true");
  expect(document.activeElement).toBe(row("House Orren"));
});

test("open everything inside and close all folders", async () => {
  await start();
  await pick(row(/^The Crown/), "Open everything inside");
  expect(row("Robin Vail")).toBeTruthy();
  await pick(row(/^The Crown/), "Close all folders");
  no("Robin Vail");
  no(/^Claimants/);
});

test("indent stops growing in deep folders", async () => {
  folders = Array.from({ length: 20 }, (_, i) => ({ id: `d${i}`, name: `Level ${i}`, parent_id: i ? `d${i - 1}` : null }));
  await start();
  await pick(row(/^Level 0/), "Open everything inside");
  const deepest = row(/^Level 19/).closest("ul")!;
  expect(deepest.classList.contains("flat")).toBe(true);
});

test("moving a folder leaves out itself, what is inside and where it is", async () => {
  await start();
  await pick(row(/^The Crown/), "Move to folder…");
  expect(within(screen.getByRole("dialog")).getAllByRole("option").map((o) => o.textContent!.trim())).toEqual(["The river country", "New folder…"]);
});

/** The next call of `cmd` is refused. */
const refuseOnce = (cmd: string, message: string) => {
  const plain = invoke.getMockImplementation()!;
  let used = false;
  invoke.mockImplementation((c: string, a: unknown) => (c === cmd && !used ? ((used = true), refuse(message)) : plain(c, a)));
};
const calls = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).length;
const release = async (cmd: string) => {
  hold = null;
  held[cmd].forEach((go) => go());
  held[cmd] = [];
  await settle();
};
const filterBy = async (text: string) => {
  fireEvent.change(within(sidebar()).getByLabelText("Filter entries"), { target: { value: text } });
  await settle();
};
const moveOrren = async () => {
  await click(row(/^The Crown/));
  await pick(row("House Orren"), "Move to folder…");
  await choose("The river country");
};

test("Alt+Left on a tree row goes back, and F2 is not left to the browser", async () => {
  await start();
  await click(row(/^The Crown/));
  await click(row("House Orren"));
  row(/^The Crown/).focus();
  await key("ArrowLeft", document.activeElement!, { altKey: true });
  expect(row(/^The Crown/).getAttribute("aria-expanded")).toBe("true");
  expect(screen.getByRole("region", { name: "Overview" })).toBeTruthy();
  expect(fireEvent.keyDown(row(/^The Crown/), { key: "F2" })).toBe(false);
});

test("a new entry that can't be put into its folder says why", async () => {
  await start();
  refuseOnce("move_to_folder", "that folder was not found");
  await pick(row(/^The Crown/), "New entry in this folder…");
  await choose("People");
  expect(toast()!.textContent).toBe("that folder was not found");
});

test("a refused name stays in its box when the box is left for a page", async () => {
  await start();
  await click(row(/^Not in a folder/));
  row(/^The Crown/).focus();
  await key("F2");
  fireEvent.change(nameBox(), { target: { value: "The river country" } });
  await click(row("Hob Miller"));
  expect(screen.getByRole("region", { name: "Hob Miller" })).toBeTruthy();
  expect(nameBox().value).toBe("The river country");
  expect(within(sidebar()).getByRole("alert").textContent).toMatch(/already a folder/);
});

test("an unchanged or refused name leaves the last folder change to undo", async () => {
  await start();
  await moveOrren();
  row(/^The Crown/).focus();
  await key("F2");
  await key("Enter", nameBox());
  expect(calls("rename_folder")).toBe(0);
  row(/^The Crown/).focus();
  await key("F2");
  await type("The river country");
  await key("Escape", nameBox());
  expect(undoButton()).toBeTruthy();
  await ctrlZ();
  expect(filed.orren).toBe("crown");
});

test("the filter shows everything inside a folder it found", async () => {
  folders.push({ id: "kings", name: "Kings", parent_id: "river" });
  names.ria = "River Ria";
  filed.ria = "river";
  filed.hob = "kings";
  await start();
  await filterBy("river");
  // An entry inside matches too: the folder still lists all of its own.
  expect(row("River Ria")).toBeTruthy();
  expect(row("Vailford")).toBeTruthy();
  await click(row(/^Kings/));
  expect(row("Hob Miller")).toBeTruthy();
});

test("rows the filter holds open don't close, and Left goes to their parent", async () => {
  await start();
  await filterBy("vail");
  await click(row(/^Claimants/));
  row(/^Claimants/).focus();
  await key("ArrowLeft");
  expect(document.activeElement).toBe(row(/^The Crown/));
  await filterBy("");
  expect(row(/^The Crown/).getAttribute("aria-expanded")).toBe("false");
});

test("Ctrl+Z keeps the focus in the tree when the row goes away", async () => {
  await start();
  await click(row("New folder"));
  await type("Heirs");
  await key("z", document.activeElement!, { ctrlKey: true });
  expect(sidebar().contains(document.activeElement)).toBe(true);
  expect(document.activeElement!.getAttribute("data-row")).toBeTruthy();
});

test("Ctrl+Z after a move takes the focus back with the entry", async () => {
  await start();
  await moveOrren();
  expect(document.activeElement).toBe(row("House Orren"));
  await key("z", document.activeElement!, { ctrlKey: true });
  expect(document.activeElement).toBe(row("House Orren"));
  expect(row("House Orren").getAttribute("data-filed")).toBe("crown");
});

test("the last Show 200 more goes to the first new row", async () => {
  for (let i = 0; i < 250; i++) names[`n${i}`] = `Entry ${String(i).padStart(3, "0")}`;
  await start();
  await click(row(/^Not in a folder/));
  await click(row("Show 200 more"));
  expect(document.activeElement).toBe(sidebar().querySelectorAll(".leaf")[200]);
});

test("leaving the window doesn't keep a half-typed name", async () => {
  await start();
  await click(row("New folder"));
  fireEvent.change(nameBox(), { target: { value: "Hei" } });
  fireEvent.blur(nameBox()); // as Alt+Tab does: the box stays the focused element
  await settle();
  expect(calls("create_folder")).toBe(0);
  expect(nameBox().value).toBe("Hei");
});

test("a slow answer for one name leaves the next box alone", async () => {
  await start();
  await click(row("New folder"));
  hold = "create_folder";
  await type("One");
  await click(row("New folder"));
  hold = null;
  await release("create_folder");
  expect(nameBox()).toBeTruthy();
  await type("Two");
  expect(folders.map((f) => f.name)).toContain("Two");
});

test("Ctrl+Z before a move has answered leaves the page's text alone", async () => {
  await start();
  await click(row(/^The Crown/));
  await click(row("House Orren"));
  hold = "move_to_folder";
  await pick(row("House Orren"), "Take out of its folder");
  await ctrlZ();
  expect(invoke).not.toHaveBeenCalledWith("entry_history", expect.anything());
  await release("move_to_folder");
});

test("a folder moved to the top goes to the top level, and Not in a folder stays shut", async () => {
  await start();
  await click(row(/^The Crown/));
  await pick(row(/^Claimants/), "Move to folder…");
  await choose("Top level");
  expect(toast()!.textContent).toBe("Moved Claimants to the top level Undo");
  expect(row(/^Not in a folder/).getAttribute("aria-expanded")).toBe("false");
});

test("a click on a row counts while a name is being typed", async () => {
  await start();
  await click(row(/^Not in a folder/));
  await click(row("New folder"));
  fireEvent.change(nameBox(), { target: { value: "Heirs" } });
  const hob = row("Hob Miller");
  fireEvent.mouseDown(hob);
  hob.focus();
  await settle();
  expect(calls("create_folder")).toBe(0); // nothing moves under the pointer
  fireEvent.mouseUp(hob);
  fireEvent.click(hob);
  await settle();
  expect(screen.getByRole("region", { name: "Hob Miller" })).toBeTruthy();
  expect(folders.map((f) => f.name)).toContain("Heirs");
});

test("the page's right-click menu offers undo and redo of a folder change", async () => {
  await start();
  await pick(row(/^The Crown/), "Delete folder");
  await pick(document.querySelector(".page")!, "Undo");
  expect(folders.some((f) => f.id === "crown")).toBe(true);
  await pick(document.querySelector(".page")!, "Redo");
  expect(folders.some((f) => f.id === "crown")).toBe(false);
});

const at = { clientX: 50, clientY: 50, buttons: 1, button: 0, pointerType: "mouse" };
const press = (on: Element) => fireEvent.pointerDown(on, at);
const over = (on: Element, more = {}) => fireEvent.pointerMove(on, { ...at, clientX: 90, ...more });
const drop = async (on: Element) => {
  fireEvent.pointerUp(on, { ...at, buttons: 0 });
  await settle();
};
const drag = async (from: Element, to: Element) => {
  press(from);
  over(to);
  await drop(to);
};
const lit = () => [...document.querySelectorAll(".drop")].map((l) => l.textContent!.trim());
const chip = () => document.querySelector(".drag-chip");
const picked = () => [...sidebar().querySelectorAll(".picked")].map((r) => r.textContent);
const selected = () => screen.queryByText(/^\d+ (entry|entries) selected$/)?.textContent;
const openAll = async () => {
  await click(row(/^The Crown/));
  await click(row(/^Claimants/));
  await click(row(/^Not in a folder/));
};

test("an entry is dragged onto a folder, which lights up, with its name at the pointer", async () => {
  await start();
  await openAll();
  press(row("House Orren"));
  over(row(/^The river country/));
  expect(lit()).toEqual(["The river country 1"]);
  expect(chip()!.textContent).toBe("House Orren");
  await drop(row(/^The river country/));
  expect(filed.orren).toBe("river");
  expect(chip()).toBeNull();
  expect(calls("move_to_folder")).toBe(1);
  expect(toast()!.textContent).toBe("Moved House Orren to The river country Undo");
  await drag(row("House Orren"), row(/^Not in a folder/));
  expect(filed.orren).toBeNull();
});

test("an entry let go over an entry's relationships is offered to them, a folder is not", async () => {
  await start();
  await openAll();
  const rels = document.body.appendChild(Object.assign(document.createElement("section"), { className: "rels" }));
  const heard = vi.fn();
  window.addEventListener("sws:entry-dropped", heard);
  await drag(row("House Orren"), rels);
  expect(heard.mock.calls.map(([e]) => (e as CustomEvent).detail)).toEqual([{ id: "orren", name: "House Orren" }]);
  await drag(row(/^The river country/), rels);
  expect(heard).toHaveBeenCalledTimes(1);
  expect(calls("move_to_folder")).toBe(0);
  window.removeEventListener("sws:entry-dropped", heard);
  rels.remove();
});

test("a plain click, even with a shaky hand, still opens the entry", async () => {
  await start();
  await openAll();
  press(row("House Orren"));
  over(row("House Orren"), { clientX: 52 });
  await drop(row("House Orren"));
  await click(row("House Orren"));
  expect(screen.getByRole("region", { name: "House Orren" })).toBeTruthy();
  expect(calls("move_to_folder")).toBe(0);
});

test("a folder dropped on itself, its own child or where it is does nothing", async () => {
  await start();
  await openAll();
  for (const target of [/^The Crown/, /^Claimants/, /^Not in a folder/]) {
    press(row(/^The Crown/));
    over(row(target));
    expect(lit()).toEqual([]);
    await drop(row(target));
  }
  await drag(row(/^Claimants/), row(/^The Crown/));
  await drag(row("House Orren"), row(/^The Crown/));
  expect(calls("move_to_folder")).toBe(0);
  // Letting go where it began is no click either.
  press(row(/^The Crown/));
  over(row("House Orren"));
  over(row(/^The Crown/));
  fireEvent.pointerUp(row(/^The Crown/), at);
  fireEvent.click(row(/^The Crown/));
  await settle();
  expect(row(/^The Crown/).getAttribute("aria-expanded")).toBe("true");
});

test("a folder goes to the top level by the strip or the empty part of the tree", async () => {
  await start();
  await openAll();
  expect(screen.queryByText("Top level")).toBeNull();
  press(row(/^Claimants/));
  over(row(/^The river country/));
  const strip = screen.getByText("Top level");
  over(strip);
  expect(lit()).toEqual(["Top level"]);
  await drop(strip);
  expect(folders.find((f) => f.id === "claim")!.parent_id).toBeNull();
  await drag(row(/^Claimants/), row(/^The river country/));
  await drag(row(/^Claimants/), sidebar().querySelector(".folders")!);
  expect(folders.find((f) => f.id === "claim")!.parent_id).toBeNull();
});

test("Esc cancels a drag", async () => {
  await start();
  await openAll();
  press(row("House Orren"));
  over(row(/^The river country/));
  fireEvent.keyDown(window, { key: "Escape" });
  expect(chip()).toBeNull();
  expect(lit()).toEqual([]);
  await drop(row(/^The river country/));
  expect(calls("move_to_folder")).toBe(0);
});

test("a closed folder opens after a moment under the pointer, not at once", async () => {
  await start();
  await click(row(/^Not in a folder/));
  press(row("Hob Miller"));
  over(row(/^The Crown/));
  await act(() => new Promise((r) => setTimeout(r, 300)));
  expect(row(/^The Crown/).getAttribute("aria-expanded")).toBe("false");
  await act(() => new Promise((r) => setTimeout(r, 400)));
  expect(row(/^The Crown/).getAttribute("aria-expanded")).toBe("true");
  await drop(row(/^Claimants/));
  expect(filed.hob).toBe("claim");
});

test("the list scrolls while dragging near its edge", async () => {
  await start();
  await openAll();
  const list = sidebar();
  list.getBoundingClientRect = () => ({ top: 0, bottom: 300 }) as DOMRect;
  press(row("House Orren"));
  over(row(/^The river country/), { clientY: 290 });
  await act(() => new Promise((r) => setTimeout(r, 120)));
  expect(list.scrollTop).toBeGreaterThan(0);
  fireEvent.keyDown(window, { key: "Escape" });
  const there = list.scrollTop;
  await act(() => new Promise((r) => setTimeout(r, 80)));
  expect(list.scrollTop).toBe(there);
});

test("a file dropped from outside does nothing, and text drags are left alone", async () => {
  render(<App />);
  await settle();
  const file = { types: ["Files"], dropEffect: "copy" };
  expect(fireEvent.dragEnter(document.body, { dataTransfer: file })).toBe(false);
  expect(fireEvent.dragOver(document.body, { dataTransfer: file })).toBe(false);
  expect(file.dropEffect).toBe("none");
  expect(fireEvent.drop(document.body, { dataTransfer: file })).toBe(false);
  expect(fireEvent.drop(document.body, { dataTransfer: { types: ["text/plain"] } })).toBe(true);
});

test("Ctrl+click and Shift+click pick several, a plain click opens and clears, Esc clears", async () => {
  await start();
  await openAll();
  fireEvent.click(row("House Orren"), { ctrlKey: true });
  expect(picked()).toEqual(["House Orren"]);
  expect(selected()).toBe("1 entry selected");
  fireEvent.click(row("Hob Miller"), { ctrlKey: true });
  expect(picked()).toEqual(["House Orren", "Hob Miller"]);
  expect(row("Hob Miller").getAttribute("aria-describedby")).toBeTruthy();
  fireEvent.click(row("Hob Miller"), { ctrlKey: true });
  expect(picked()).toEqual(["House Orren"]);
  await click(row("Robin Vail"));
  expect(picked()).toEqual([]);
  fireEvent.click(row("Hob Miller"), { shiftKey: true });
  expect(picked()).toEqual(["Robin Vail", "House Orren", "Hob Miller"]);
  await key("Escape", row("Hob Miller"));
  expect(picked()).toEqual([]);
  // What was just opened goes along with the first Ctrl+click, as in a file manager.
  await click(row("Robin Vail"));
  fireEvent.click(row("Hob Miller"), { ctrlKey: true });
  expect(picked()).toEqual(["Robin Vail", "Hob Miller"]);
  expect(screen.getByRole("region", { name: "Robin Vail" })).toBeTruthy();
});

test("Ctrl+Space and Shift+arrows pick on the keyboard", async () => {
  await start();
  await openAll();
  row("Robin Vail").focus();
  await key(" ", document.activeElement!, { ctrlKey: true });
  expect(picked()).toEqual(["Robin Vail"]);
  await key(" ", document.activeElement!, { ctrlKey: true });
  expect(picked()).toEqual([]);
  await key("ArrowDown", document.activeElement!, { shiftKey: true });
  expect(document.activeElement).toBe(row("House Orren"));
  expect(picked()).toEqual(["Robin Vail", "House Orren"]);
  await key("ArrowUp", document.activeElement!, { shiftKey: true });
  expect(picked()).toEqual(["Robin Vail"]);
});

test("the menu on a picked row acts on all, with one undo", async () => {
  await start();
  await openAll();
  fireEvent.click(row("House Orren"), { ctrlKey: true });
  fireEvent.click(row("Hob Miller"), { ctrlKey: true });
  await menu(row("Hob Miller"));
  expect(screen.getByRole("menu").getAttribute("aria-label")).toBe("2 entries");
  expect(items()).toEqual(["Move to folder…", "Take out of their folders", "Archive (can be restored)"]);
  await click(screen.getByRole("menuitem", { name: "Move to folder…" }));
  expect(screen.getByRole("dialog", { name: "Move 2 entries to…" })).toBeTruthy();
  await choose("The river country");
  expect([filed.orren, filed.hob]).toEqual(["river", "river"]);
  expect(calls("move_to_folder")).toBe(1);
  expect(toast()!.textContent).toBe("Moved 2 entries to The river country Undo");
  await ctrlZ();
  expect([filed.orren, filed.hob ?? null]).toEqual(["crown", null]);
  expect(calls("undo_filing")).toBe(1);
});

test("the menu on a row that isn't picked acts on it alone", async () => {
  await start();
  await openAll();
  fireEvent.click(row("House Orren"), { ctrlKey: true });
  fireEvent.click(row("Hob Miller"), { ctrlKey: true });
  await menu(row("Robin Vail"));
  expect(screen.getByRole("menu").getAttribute("aria-label")).toBe("Robin Vail");
  expect(items()).toContain("Open");
  expect(picked()).toEqual([]);
});

test("picked entries are dragged together and can all be taken out or archived", async () => {
  await start();
  await openAll();
  fireEvent.click(row("House Orren"), { ctrlKey: true });
  fireEvent.click(row("Robin Vail"), { ctrlKey: true });
  press(row("Robin Vail"));
  over(row(/^The river country/));
  expect(chip()!.textContent).toBe("2 entries");
  await drop(row(/^The river country/));
  expect([filed.orren, filed.robin]).toEqual(["river", "river"]);
  expect(calls("move_to_folder")).toBe(1);
  await pick(row("Robin Vail"), "Take out of their folders");
  expect([filed.orren, filed.robin]).toEqual([null, null]);
  expect(toast()!.textContent).toBe("Took 2 entries out of their folders Undo");
  await pick(row("Robin Vail"), "Archive");
  expect(calls("archive_entry")).toBe(2);
  expect(picked()).toEqual([]);
  expect(selected()).toBeUndefined();
});

test("the selection goes with the timeline and leaves out what is no longer listed", async () => {
  await start();
  await openAll();
  fireEvent.click(row("House Orren"), { ctrlKey: true });
  fireEvent.click(row("Hob Miller"), { ctrlKey: true });
  await click(row(/^The Crown/)); // closed, so what is inside is picked no longer
  expect(selected()).toBe("1 entry selected");
  fireEvent.change(screen.getByLabelText("Timeline"), { target: { value: "alt" } });
  await settle();
  expect(selected()).toBeUndefined();
});

const editable = () => {
  const plain = invoke.getMockImplementation()!;
  invoke.mockImplementation((c: string, a: any) => (c === "update_entry" ? Promise.resolve({ entry: answer("get_entry", a), problems: [] }) : plain(c, a)));
};
const atWidth = (width: number) => {
  window.matchMedia = ((query: string) => ({ matches: width <= Number(/max-width: (\d+)px/.exec(query)?.[1] ?? -1), addEventListener() {}, removeEventListener() {} })) as unknown as typeof window.matchMedia;
};
const pickTwo = async () => {
  fireEvent.click(row("House Orren"), { ctrlKey: true });
  fireEvent.click(row("Hob Miller"), { ctrlKey: true });
};

test("archiving several while going to another page doesn't bring the old one back", async () => {
  await start();
  await openAll();
  await click(row(/^The river country/));
  await click(row("House Orren"));
  fireEvent.click(row("Hob Miller"), { ctrlKey: true });
  hold = "archive_entry";
  await pick(row("Hob Miller"), "Archive");
  hold = null;
  await click(row("Vailford"));
  await release("archive_entry");
  await release("archive_entry");
  expect(screen.getByRole("region", { name: "Vailford" })).toBeTruthy();
  expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Vailford");
});

test("an entry taken out of the selection doesn't come back into it", async () => {
  await start();
  await openAll();
  fireEvent.click(row("House Orren"), { ctrlKey: true });
  fireEvent.click(row("House Orren"), { ctrlKey: true });
  fireEvent.click(row("Hob Miller"), { ctrlKey: true });
  expect(picked()).toEqual(["Hob Miller"]);
  // After Esc.
  await click(row("Robin Vail"));
  fireEvent.click(row("Hob Miller"), { ctrlKey: true });
  await key("Escape", row("Hob Miller"));
  fireEvent.click(row("House Orren"), { ctrlKey: true });
  expect(picked()).toEqual(["House Orren"]);
  // After a drag given up.
  await click(row("Robin Vail"));
  press(row("Robin Vail"));
  over(row(/^The river country/));
  fireEvent.keyDown(window, { key: "Escape" });
  await drop(row("Robin Vail"));
  fireEvent.click(row("Hob Miller"), { ctrlKey: true });
  expect(picked()).toEqual(["Hob Miller"]);
});

test("a dropped web link is refused, except where text is written", async () => {
  render(<App />);
  await settle();
  const link = { types: ["text/uri-list", "text/plain"], dropEffect: "copy" };
  expect(fireEvent.dragOver(document.body, { dataTransfer: link })).toBe(false);
  expect(fireEvent.drop(document.body, { dataTransfer: link })).toBe(false);
  for (const html of ['<input type="text">', "<textarea></textarea>", '<div contenteditable="true"><p></p></div>']) {
    const holder = document.body.appendChild(document.createElement("div"));
    holder.innerHTML = html;
    const inner = holder.querySelector("p") ?? holder.firstElementChild!;
    expect(fireEvent.drop(inner, { dataTransfer: link })).toBe(true);
    expect(fireEvent.drop(inner, { dataTransfer: { types: ["Files"] } })).toBe(false);
    holder.remove();
  }
});

test("a refused name is told in the toast when its box can't be seen", async () => {
  folders.push({ id: "heirs", name: "Heirs", parent_id: "crown" });
  await start();
  const refused = async (away: () => Promise<void>) => {
    row(/^Claimants/).focus();
    await key("F2");
    hold = "rename_folder";
    await type("Heirs");
    hold = null;
    await away();
    await release("rename_folder");
    expect(toast()!.textContent).toBe("there is already a folder named Heirs there");
  };
  await click(row(/^The Crown/));
  await refused(() => click(row(/^The Crown/)));
  await click(row(/^The Crown/));
  await key("Escape", nameBox());
  await refused(() => click(row("Types")));
});

test("a refused name is told when the drawer has been shut", async () => {
  atWidth(500);
  await start();
  await click(screen.getByRole("button", { name: "Sidebar" }));
  await click(row(/^Not in a folder/));
  await click(row("New folder"));
  hold = "create_folder";
  await type("The Crown");
  hold = null;
  await click(row("Hob Miller"));
  await release("create_folder");
  expect(toast()!.textContent).toBe("there is already a folder named The Crown there");
});

test("New folder twice doesn't propose the same name", async () => {
  await start();
  await click(row("New folder"));
  hold = "create_folder";
  row("New folder").focus(); // as a real press does
  await click(row("New folder"));
  hold = null;
  expect(nameBox().value).toBe("New folder (2)");
  expect(document.activeElement).toBe(nameBox());
});

test("after a drag given up with Esc the next click still counts", async () => {
  await start();
  await openAll();
  press(row("House Orren"));
  over(row(/^The river country/));
  fireEvent.keyDown(window, { key: "Escape" });
  // Let go outside the window: no pointerup comes.
  press(row("Hob Miller"));
  fireEvent.pointerUp(row("Hob Miller"), at);
  await click(row("Hob Miller"));
  expect(screen.getByRole("region", { name: "Hob Miller" })).toBeTruthy();
});

test("a right-click during a drag ends it", async () => {
  await start();
  await openAll();
  press(row("House Orren"));
  over(row(/^The river country/));
  fireEvent.contextMenu(row(/^The river country/));
  expect(chip()).toBeNull();
  await drop(row(/^The river country/));
  expect(calls("move_to_folder")).toBe(0);
});

test("what fails to be archived is counted, stays picked, and the rest goes on", async () => {
  await start();
  await openAll();
  await pickTwo();
  fireEvent.click(row("Robin Vail"), { ctrlKey: true });
  refuseOnce("archive_entry", "it is in use");
  await pick(row("Robin Vail"), "Archive");
  expect(calls("archive_entry")).toBe(3);
  expect(toast()!.textContent).toBe("2 of 3 archived: it is in use");
  expect(picked()).toEqual(["House Orren"]);
});

test("archiving several finishes the editing of one of them first", async () => {
  editable();
  await start();
  await openAll();
  await click(row("House Orren"));
  await click(screen.getByRole("button", { name: "Edit" }));
  fireEvent.change(screen.getByLabelText("Name"), { target: { value: "House Orr" } });
  fireEvent.click(row("Hob Miller"), { ctrlKey: true });
  await pick(row("Hob Miller"), "Archive");
  const order = invoke.mock.calls.map((c) => c[0]).filter((c) => c === "update_entry" || c === "archive_entry");
  expect(order[0]).toBe("update_entry");
});

test("a drag over the same place moves the name without drawing the tree again", async () => {
  let drawn = 0;
  render(
    <Profiler id="w" onRender={() => drawn++}>
      <Workspace universe={vael} onClose={() => {}} />
    </Profiler>,
  );
  await settle();
  await click(row(/^Not in a folder/));
  press(row("Hob Miller"));
  over(row(/^The Crown/));
  const before = drawn;
  for (const x of [91, 95, 120]) over(row(/^The Crown/), { clientX: x });
  expect(drawn).toBe(before);
  expect((chip() as HTMLElement).style.left).toBe("134px");
  fireEvent.keyDown(window, { key: "Escape" });
});

test("a drop on an entry row or inside an open folder goes into that folder", async () => {
  await start();
  await openAll();
  press(row("Hob Miller"));
  over(row("Robin Vail"));
  expect(lit()).toEqual(["Claimants 1"]);
  await drop(row("Robin Vail"));
  expect(filed.hob).toBe("claim");
  await drag(row("Hob Miller"), row("House Orren").closest("ul")!);
  expect(filed.hob).toBe("crown");
});

test("rows under Not in a folder take entries, not folders", async () => {
  await start();
  await openAll();
  press(row(/^Claimants/));
  over(row("Hob Miller"));
  expect(lit()).toEqual([]);
  await drop(row("Hob Miller"));
  expect(calls("move_to_folder")).toBe(0);
  await drag(row("House Orren"), row("Hob Miller"));
  expect(filed.orren).toBeNull();
});
