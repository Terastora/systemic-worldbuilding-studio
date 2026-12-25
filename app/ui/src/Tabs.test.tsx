import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Entry } from "./bindings/Entry";
import { fit } from "./Tabs";
import { openPages } from "./testing";
import Workspace from "./Workspace";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 7, created_at: "2026-12-21T00:00:00Z", archived: false };
const entry = (id: string, name: string, archived = false): Entry => ({
  id, name, type_id: "person", type_name: "People", summary: "", body_md: "", canon_status: "canon", canon_label: "Canon", attributes: "{}",
  dates_meta: "{}", dates_unread: [], linked_from: [], archived_links: [], box_caption: "", sources: "", author_notes: "", links: [], archived, own_version: true, aliases: [], tags: [], attachments: [], calculated: [],
});
const all = [entry("a", "Ada"), entry("b", "Bo"), entry("c", "Cyrus the very long named"), entry("d", "Dee", true)];

const type = (id: string) => ({ id, key: id, name: "People", parent_type_id: null, schema_version: 1, fields: [], inherited: [], entry_count: 0, child_count: 0 });
beforeEach(() => {
  localStorage.clear();
  invoke.mockReset();
  invoke.mockImplementation((cmd: string, args: { id?: string }) =>
    Promise.resolve(
      {
        list_timelines: [{ id: "canon", name: "Canon", parent_id: null }],
        list_categories: [{ type_id: "person", key: "person", name: "People", count: 4 }],
        list_entries: all.map(({ id, name }) => ({ id, name, summary: "", aliases: [] })),
        get_entry: all.find((e) => e.id === args?.id) ?? null,
        update_entry: { entry: all[0], problems: [] },
        get_type: type("person"),
      }[cmd],
    ),
  );
});
afterEach(() => (cleanup(), vi.restoreAllMocks()));

const sidebar = () => screen.getByRole("navigation", { name: "Encyclopedia" });
const strip = () => within(openPages());
const names = () => strip().getAllByRole("button", { name: /^(?!Close)/ }).map((b) => b.textContent);
const current = () => strip().getAllByRole("button").find((b) => b.getAttribute("aria-current") === "page")!.textContent;
const tab = (name: string) => strip().getByRole("button", { name }).closest("li")!;
const settle = () => act(async () => void (await new Promise((done) => setTimeout(done, 0))));
/** A universe with a tab for each, the last one open. */
async function open(...who: string[]) {
  render(<Workspace universe={vael} onClose={() => {}} />);
  fireEvent.click(await within(sidebar()).findByRole("button", { name: /^People/ }));
  for (const name of who) fireEvent.click(await within(sidebar()).findByRole("button", { name }));
  await settle();
}
const click = async (name: string, detail = 1) => {
  fireEvent.click(strip().getByRole("button", { name }), { detail });
  await settle();
};
const menu = (name: string) => fireEvent.contextMenu(strip().getByRole("button", { name }));
const pick = async (label: RegExp) => {
  fireEvent.click(screen.getByRole("menuitem", { name: label }));
  await settle();
};

test("fit_gives_the_tab_taking_the_place_the_closed_ones_width", () => {
  const boxes = [{ left: 0, right: 100 }, { left: 105, right: 165 }, { left: 170, right: 370 }];
  expect(fit(boxes, 0)).toEqual({ at: 1, width: 100, end: 305 });
  // The row ends where the next one's new right edge and the rest put it.
  expect(fit(boxes, 1)).toEqual({ at: 2, width: 60, end: 165 });
});

test("fit_widens_the_one_before_the_last_up_to_where_the_last_ended", () => {
  expect(fit([{ left: 0, right: 100 }, { left: 105, right: 165 }], 1)).toEqual({ at: 0, width: 165, end: 165 });
  expect(fit([{ left: 0, right: 100 }], 0)).toBeNull();
});

/** Tabs side by side, 100, 60 and 200 wide after the Overview, as a browser would measure them. */
function layout() {
  const widths: Record<string, number> = { overview: 80, a: 100, b: 60, c: 200 };
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    let left = 0;
    for (const li of this.parentElement?.querySelectorAll<HTMLElement>("li[data-tab]") ?? []) {
      const width = parseFloat(li.style.width) || widths[li.dataset.tab!];
      if (li === this) return new DOMRect(left, 0, width, 30);
      left += width + 5;
    }
    return new DOMRect(0, 0, 0, 0);
  });
}

test("clicking_at_the_same_spot_closes_one_tab_after_another", async () => {
  await open("Ada", "Bo", "Cyrus the very long named");
  layout();
  await click("Close Ada");
  expect(tab("Bo").style.width).toBe("100px");
  await click("Close Bo");
  expect(tab("Cyrus the very long named").style.width).toBe("100px");
  await click("Close Cyrus the very long named");
  expect(names()).toEqual(["Overview"]);
});

test("after_the_last_tab_the_one_before_reaches_to_where_it_ended", async () => {
  await open("Ada", "Bo");
  layout();
  await click("Close Bo");
  // Ada starts at 85, Bo ended at 250.
  expect(tab("Ada").style.width).toBe("165px");
});

test("the_tabs_settle_when_the_pointer_leaves_and_only_then_scroll_to_the_open_one", async () => {
  await open("Ada", "Bo", "Cyrus the very long named");
  const scroll = vi.fn();
  Element.prototype.scrollIntoView = scroll;
  layout();
  await click("Close Cyrus the very long named");
  expect(scroll).not.toHaveBeenCalled();
  fireEvent.mouseLeave(openPages().querySelector("ul")!);
  expect(tab("Bo").style.width).toBe("");
  expect(scroll).toHaveBeenCalled();
  delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
});

test("a_close_by_keyboard_leaves_the_widths_alone", async () => {
  await open("Ada", "Bo");
  layout();
  await click("Close Ada", 0);
  expect(tab("Bo").style.width).toBe("");
});

test("closing_the_open_tab_opens_the_one_to_the_right_else_the_one_to_the_left", async () => {
  await open("Ada", "Bo", "Cyrus the very long named");
  await click("Ada");
  await click("Close Ada");
  expect(current()).toBe("Bo");
  await click("Cyrus the very long named");
  fireEvent.keyDown(window, { key: "w", ctrlKey: true });
  await settle();
  expect(current()).toBe("Bo");
  await click("Close Bo");
  expect(current()).toBe("Overview");
});

test("closing_another_tab_keeps_the_open_one", async () => {
  await open("Ada", "Bo");
  await click("Close Ada");
  expect(current()).toBe("Bo");
});

test("the_middle_button_closes_a_tab_but_not_the_overview", async () => {
  await open("Ada", "Bo");
  const middle = (name: string) => fireEvent(strip().getByRole("button", { name }), new MouseEvent("auxclick", { bubbles: true, button: 1 }));
  middle("Ada");
  middle("Overview");
  await settle();
  expect(names()).toEqual(["Overview", "Bo"]);
});

test("a_tabs_menu_lists_every_way_of_closing_and_what_its_entry_can_do", async () => {
  await open("Ada", "Bo", "Cyrus the very long named");
  menu("Ada");
  const items = screen.getAllByRole("menuitem").map((m) => m.textContent!.trim());
  expect(items.slice(0, 4)).toEqual(["Close", "Close others", "Close those to the right", "Close all"]);
  for (const own of ["Open", "Edit", "Archive", "Choose a picture…"]) expect(items.some((i) => i!.startsWith(own))).toBe(true);
  await pick(/^Close those to the right/);
  expect(names()).toEqual(["Overview", "Ada"]);
  expect(current()).toBe("Ada");
});

test("close_others_and_close_all", async () => {
  await open("Ada", "Bo", "Cyrus the very long named");
  menu("Bo");
  await pick(/^Close others/);
  expect(names()).toEqual(["Overview", "Bo"]);
  expect(current()).toBe("Bo");
  menu("Overview");
  await pick(/^Close all/);
  expect(names()).toEqual(["Overview"]);
  expect(current()).toBe("Overview");
});

test("a_type_tabs_menu_has_the_types_own_items", async () => {
  await open();
  fireEvent.click(await screen.findByRole("button", { name: "4 People" }));
  menu("People");
  const items = screen.getAllByRole("menuitem").map((m) => m.textContent!.trim());
  expect(items).toContain("Edit type");
  expect(items.some((i) => i!.startsWith("New entry"))).toBe(true);
});

test("an_archived_entrys_tab_offers_restore_not_edit", async () => {
  await open("Dee", "Ada");
  menu("Dee");
  const items = screen.getAllByRole("menuitem").map((m) => m.textContent!.trim());
  expect(items).toContain("Restore");
  expect(items).not.toContain("Edit");
});

test("closing_tabs_one_after_another_keeps_what_was_just_written", async () => {
  await open("Bo", "Ada");
  fireEvent.click(screen.getByRole("button", { name: "Edit" }));
  fireEvent.change(screen.getByLabelText("Summary"), { target: { value: "Half a thought" } });
  fireEvent.click(strip().getByRole("button", { name: "Close Ada" }), { detail: 1 });
  fireEvent.click(strip().getByRole("button", { name: "Close Bo" }), { detail: 1 });
  await settle();
  expect(invoke).toHaveBeenCalledWith("update_entry", expect.objectContaining({ id: "a", patch: expect.objectContaining({ summary: "Half a thought" }) }));
});

const dialog = () => screen.queryByRole("dialog");
const button = (name: string) => screen.getByRole("button", { name });
/** Ada, the type's editor (with a new field, unless `unchanged`) and a new kind with a name, then Ada again. */
async function editors(unchanged = false, onClose = () => {}) {
  render(<Workspace universe={vael} onClose={onClose} />);
  fireEvent.click(await within(sidebar()).findByRole("button", { name: /^People/ }));
  fireEvent.click(await screen.findByRole("button", { name: "4 People" }));
  fireEvent.click(await screen.findByRole("button", { name: "Edit type" }));
  await settle();
  if (!unchanged) fireEvent.click(button("Add field"));
  await settle();
  fireEvent.click(within(sidebar()).getByRole("button", { name: "New kind of relationship" }));
  await settle();
  if (!unchanged) fireEvent.click(screen.getByRole("button", { name: /^Start from nothing/ }));
  if (!unchanged) fireEvent.change(screen.getByLabelText("Name of this kind"), { target: { value: "Oath" } });
  fireEvent.click(within(sidebar()).getByRole("button", { name: "Ada" }));
  await settle();
}

test("editors_opened_and_not_changed_close_at_once", async () => {
  await editors(true);
  await click("Close Edit People");
  await click("Close New kind of relationship");
  expect(dialog()).toBeNull();
  expect(names()).toEqual(["Overview", "People", "Ada"]);
});

for (const [how, close] of Object.entries<() => Promise<unknown>>({
  "the ×": () => click("Close Edit People"),
  "the middle button": async () => void fireEvent(strip().getByRole("button", { name: "Edit People" }), new MouseEvent("auxclick", { bubbles: true, button: 1 })),
  "its menu": async () => (menu("Edit People"), pick(/^Close$/)),
  Ctrl_W: async () => {
    await click("Edit People");
    fireEvent.keyDown(window, { key: "w", ctrlKey: true });
  },
}))
  test(`an unapplied change is asked about on closing with ${how}`, async () => {
    await editors();
    await close();
    await settle();
    expect(screen.getByRole("dialog").textContent).toContain("People has changes that aren't applied.");
    expect(current()).toBe("Edit People");
    expect(document.activeElement).toBe(button("Keep editing"));
    fireEvent.click(button("Keep editing"));
    await settle();
    expect(dialog()).toBeNull();
    expect(names()).toContain("Edit People");
    expect(screen.getByRole("button", { name: "Discard changes", hidden: false }).getAttribute("aria-disabled")).toBe("false");
  });

test("discarding_closes_the_tab_and_the_change_is_gone", async () => {
  await editors();
  await click("Close Edit People");
  const discard = within(screen.getByRole("dialog")).getByRole("button", { name: "Discard changes" });
  // The second click of a double click is no answer.
  fireEvent.click(discard, { detail: 2 });
  expect(dialog()).toBeTruthy();
  fireEvent.click(discard, { detail: 1 });
  await settle();
  expect(dialog()).toBeNull();
  expect(names()).not.toContain("Edit People");
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  await settle();
  expect(button("Discard changes").getAttribute("aria-disabled")).toBe("true");
});

test("close_all_closes_the_rest_and_asks_once_about_those_with_changes", async () => {
  await editors();
  menu("Ada");
  await pick(/^Close all/);
  expect(names()).toEqual(["Overview", "Edit People", "New kind of relationship"]);
  expect(current()).toBe("Edit People");
  expect(screen.getByRole("dialog").textContent).toContain("People, New kind of relationship have changes that aren't applied.");
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Discard changes" }));
  await settle();
  expect(names()).toEqual(["Overview"]);
});

test("a_kept_tab_holds_no_widths", async () => {
  await editors();
  layout();
  await click("Close Edit People");
  expect(openPages().querySelector("ul")!.classList.contains("held")).toBe(false);
});

test("closing_the_universe_asks_too", async () => {
  const onClose = vi.fn();
  await editors(false, onClose);
  fireEvent.click(button("Close universe"));
  await settle();
  expect(onClose).not.toHaveBeenCalled();
  expect(screen.getByRole("dialog").textContent).toContain("have changes that aren't applied.");
  fireEvent.click(button("Keep editing"));
  fireEvent.click(button("Close universe"));
  await settle();
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Discard changes" }));
  await vi.waitFor(() => expect(onClose).toHaveBeenCalled());
});
