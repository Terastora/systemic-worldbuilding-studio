import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import axe from "axe-core";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "./App";
import { openPages } from "./testing";
import Workspace from "./Workspace";

// Every screen and dialog, for a keyboard and a screen reader (#14). Contrast needs real pixels: see contrast.test.ts.
const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const vael = { id: "u1", name: "Vael", path: "F:/Worlds/Vael", schema_version: 5, created_at: "2026-12-21T00:00:00Z", archived: false };
const field = (key: string, kind: string, more = {}) => ({ id: `f-${key}`, key, label: key, kind, required: false, indexed: true, min: null, max: null, pattern: null, options: [], target_type: null, ...more });
const person = {
  id: "person", key: "person", name: "People", parent_type_id: "living", schema_version: 1, entry_count: 2, child_count: 0,
  inherited: [{ from_type_id: "living", from_type_name: "Living", field: field("born", "date") }],
  fields: [field("motto", "text", { required: true }), field("notes", "rich_text"), field("age", "number"), field("alive", "boolean"), field("rank", "enum", { options: [{ key: "k", label: "King" }] }), field("home", "reference"), field("friends", "reference_list")],
};
const ilse = {
  id: "ilse", type_id: "person", type_name: "People", name: "Ilse Varn", summary: "Queen", canon_status: "canon", canon_label: "Canon", archived: false, own_version: true, aliases: ["Owl"], tags: ["coast"],
  body_md: "## Youth\n\nBorn in [Saltmarch](swu://entity/salt).\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n- [ ] one",
  calculated: [], attributes: '{"age":3,"alive":true,"rank":"k","home":"salt","friends":["salt"]}', dates_meta: '{"from":{"calendar":"plain","entered":"soon"}}', dates_unread: ["from"],
  linked_from: [{ id: "salt", name: "Saltmarch", summary: "", aliases: [] }], archived_links: [], box_caption: "", sources: "", author_notes: "", links: [{ id: "salt", name: "Saltmarch", type_name: "People", summary: "", aliases: [] }],
  attachments: [
    { sha256: "aa", name: "harbour.png", caption: "The harbour", picture: true, kind: "PNG", bytes: 2e6, width: 640, height: 380, in_box: false, framing: {} },
    { sha256: "bb", name: "arms.png", caption: "", picture: true, kind: "PNG", bytes: 2e6, width: 340, height: 380, in_box: false, framing: {} },
    { sha256: "cc", name: "ledger.pdf", caption: "Tolls", picture: false, kind: "PDF", bytes: 3e6, width: 0, height: 0, in_box: false, framing: {} },
  ],
};
const salt = { ...ilse, id: "salt", name: "Saltmarch", body_md: "", linked_from: [], archived_links: [], box_caption: "", sources: "", author_notes: "", links: [], attachments: [], calculated: [] };
const kinds = [{
  id: "reign", key: "reign", name: "Reign", forward_label: "rules", inverse_label: "ruled by", wording: { forward_past: "", inverse_past: "", by_field: { field: "f-rank", words: {} } },
  directed: true, acyclic: false, source_must_exist: false, target_must_exist: false, allowed_source_types: ["person"], allowed_target_types: [], max_sources: 1, max_targets: null,
  fields: [field("seat", "text")], used: 4,
}];
/** As the core places a day of a year of 365 days. */
const at = (year: number, day = 1) => ({ at: year + (day - 1) / 365, year: String(year), exact: String(year * 365 + day).padStart(9, "0") });
const reigns = [1, 2, 3, 4].map((n) => ({
  id: `r${n}`, kind: "reign", inverse: true, phrase: "ruled by", other: { id: "salt", name: "Saltmarch", type_name: "People", archived: n === 1 },
  from: `year ${n}`, to: `year ${n + 1}`, from_lo: at(n), from_hi: at(n), to_lo: at(n + 1), to_hi: at(n + 1), strength: null, status: "", canon_status: "canon", source: "", notes: "Note", metadata: "{}",
  claimed_by: null, own_version: true, removed: n === 4, problems: n === 2 ? [{ key: "dates", message: "Too long" }] : [],
}));
const tied = (id: string, name: string, step: number, via: string | null) => ({ id, name, type_id: "person", type_name: "People", step, via, archived: step === 1, canon_status: "canon", from: "", to: "", more: step });
const ties = {
  nodes: [tied("ilse", "Ilse Varn", 0, null), tied("salt", "Saltmarch", 1, "r1")],
  edges: [{ id: "r1", kind: "reign", source: "salt", target: "ilse", phrase: "rules", inverse_phrase: "ruled by", from: "year 1", to: "", canon_status: "canon", fact: true, unsure: true, claimed_by: "Oren" }],
  cut: false, cut_ties: false, hidden: 0,
};
let refused = false;
/** A universe with a folder opens its sidebar by folder. */
let withFolders = false;
/** Added to the text, so that it has contents. */
let chapters = "";
beforeEach(() => {
  localStorage.clear();
  chapters = "";
  refused = false;
  withFolders = false;
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: Record<string, unknown> = {}) => {
    if (cmd === "attach") throw { kind: "Refused", message: "Programs can't be attached" };
    const entry = { ilse, salt }[args.id as string];
    return {
      list_universes: [{ path: vael.path, last_opened: "2026-12-22T10:00:00Z", info: vael, problem: null }, { path: "F:/Gone", last_opened: "2026-12-20T10:00:00Z", info: null, problem: "F:/Gone is not a universe" }],
      list_timelines: [{ id: "canon", name: "Canon", parent_id: null }],
      list_categories: [{ type_id: "person", key: "person", name: "People", count: 2 }],
      folders: { folders: withFolders ? [{ id: "crown", name: "Crown", parent_id: null, count: 1 }] : [], unfiled: 1 }, folder_entries: [salt],
      list_entries: [ilse, salt], list_archived: [{ ...salt, id: "old", name: "Oren" }],
      get_entry: entry && { ...entry, body_md: entry.body_md && entry.body_md + chapters }, get_type: person, list_canon_statuses: [{ key: "canon", label: "Canon" }], list_link_targets: [salt], list_tags: ["coast"],
      look_at_date: { line: "No month is called that.", read: false, offers: ["3 Thaw 412"], anew: null, lasted: null }, list_pictures: {}, backups_kept: 3, unused_files: { count: 3, bytes: 9e6, files: [
        { file: "dd.png", name: "blurred.png", kind: "PNG", bytes: 2e6, last_used_in: "Saltmarch", used_until: "2026-12-09T10:00:00Z" },
        { file: "ee.bin", name: "draft.pdf", kind: "PDF", bytes: 5e6, last_used_in: null, used_until: null },
        { file: "ff.tmp", name: "ff.tmp", kind: "", bytes: 2e6, last_used_in: null, used_until: null },
      ] },
      list_backups: [{ path: "F:/a.swsarchive", created_at: "2026-12-22T10:00:00Z", automatic: true, bytes: 5 }],
      entry_files: { on: true, path: "F:\\Worlds\\Vael\\Entries", writing: false, waiting: false, ended_at: "2026-12-22T10:00:00Z", stopped: null, report: { path: "", last_change: 1, entries: 2, written: 0, removed: 0, left_alone: ["Oren.md"], skipped: [{ file: "Edda.md", why: "another program is using it" }] } },
      history_info: { changes: 4, bytes: 900, keep_days: 90 },
      entry_history: [{ seq: 2, changed_at: "2026-12-22T10:00:00Z", changes: ["Name"] }, { seq: 1, changed_at: "2026-12-20T10:00:00Z", changes: ["Created"] }],
      past_entry: { ...ilse, name: "Ilse", body_md: "Old." }, find_entries: [], preview_type_change: [{ description: "Rename motto", entries_affected: 1 }],
      search: { hits: [{ id: "salt", name: "Saltmarch", type_name: "People", canon_label: "Canon", alias: null, excerpt: "" }], more: false },
      delete_entry: { deleted: !refused, referrers: [{ id: "salt", name: "Saltmarch", via: "home" }] },
      neighbourhood: ties, graph_presets: [{ id: "v1", name: "Bloodlines", depth: 3, kinds: ["gone"], archived: false, unsure: true, broken: false }, { id: "v2", name: "Worn", depth: 1, kinds: [], archived: false, unsure: false, broken: true }], relationships: reigns, relationship_types: kinds, preview_relationship_type: [],
      update_entry: { entry: ilse, problems: [{ key: "motto", message: "motto is required" }] },
    }[cmd];
  });
});
afterEach(() => {
  cleanup();
  Reflect.deleteProperty(window, "matchMedia");
});

const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 20))));
/** What the checker finds, one line each. */
async function problems() {
  const { violations } = await axe.run(document.body, { rules: { "color-contrast": { enabled: false }, "page-has-heading-one": { enabled: false } } });
  return violations.flatMap((v) => v.nodes.map((n) => `${v.id}: ${n.html.slice(0, 160)}`));
}
const keys = (k: string, on: Element | Window = window) => fireEvent.keyDown(on, { key: k, ctrlKey: true, shiftKey: true });
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const page = () => document.querySelector<HTMLElement>(".page")!;
const universe = async () => {
  render(<Workspace universe={vael} onClose={() => {}} />);
  await settle();
};
const openIlse = async () => {
  await universe();
  fireEvent.click(within(screen.getByRole("navigation", { name: "Encyclopedia" })).getByRole("button", { name: /^People/ }));
  await settle();
  fireEvent.click(within(screen.getByRole("navigation", { name: "Encyclopedia" })).getByRole("button", { name: "Ilse Varn" }));
  await settle();
};
/** Presses a button the way the keyboard does: it has the focus first. */
const use = async (b: HTMLElement) => {
  b.focus();
  fireEvent.click(b);
  await settle();
};

const editText = async () => (await openIlse(), fireEvent.click(button("Edit")), fireEvent.click(button("Visual"))); // an entry may still be in Markdown from an earlier test
const atWidth = (width: number) => {
  window.matchMedia = ((query: string) => ({ matches: width <= Number(/max-width: (\d+)px/.exec(query)?.[1] ?? -1), addEventListener() {}, removeEventListener() {} })) as unknown as typeof window.matchMedia;
};
const openFolder = async () => {
  withFolders = true;
  await universe();
  await use(button("Crown 1"));
};
const screens: Record<string, () => Promise<unknown>> = {
  "the start page": async () => void render(<App />),
  "the overview": universe,
  "the new type form": async () => (await universe(), fireEvent.click(button("New type"))),
  "a type's page": async () => (await universe(), await use(button("2 People")), fireEvent.click(button(/^Archived/))),
  "the type editor": async () => (await universe(), await use(button("2 People")), await use(button("Edit type")), await use(button("rank"))),
  "a type's review": async () => (await universe(), await use(button("2 People")), await use(button("Edit type")), await use(button("Add field")), await use(button("Review and apply"))),
  "an entry": openIlse,
  "an entry being edited": async () => {
    await openIlse();
    fireEvent.click(button("Edit"));
    fireEvent.change(screen.getByLabelText(/^motto/), { target: { value: "x" } });
    fireEvent.blur(screen.getByLabelText("Name"));
  },
  "an entry as Markdown": async () => (await openIlse(), fireEvent.click(button("Edit")), fireEvent.click(button("Markdown"))),
  "the history": async () => (await openIlse(), fireEvent.click(button("History")), await screen.findByRole("dialog", { name: /^History/ })),
  "the question before deleting": async () => {
    ilse.archived = true;
    await openIlse().finally(() => (ilse.archived = false));
    fireEvent.click(button("Delete permanently"));
    screen.getByRole("dialog");
  },
  "a link's popup": async () => (await editText(), fireEvent.click(document.querySelector(".doc [data-href]")!), screen.getByRole("button", { name: "Unlink" })),
  "the link finder": async () => (await editText(), fireEvent.click(button("Link")), screen.getByLabelText("Link to")),
  "the table size": async () => (await editText(), fireEvent.click(within(screen.getByRole("group", { name: "Formatting" })).getByRole("button", { name: "Table" })), screen.getByRole("group", { name: "Table size" })),
  "the search": async () => (await universe(), keys("F"), await settle(), fireEvent.change(screen.getByRole("combobox", { name: "Search everything" }), { target: { value: "salt" } }), await waitFor(() => screen.getByRole("option", { name: /Saltmarch/ }))),
  "the command list": async () => (await universe(), keys("P")),
  "the shortcuts": async () => (await universe(), keys("P"), fireEvent.click(screen.getByRole("option", { name: "Keyboard shortcuts" })), await settle()),
  "a kind's page": async () => (await universe(), await use(button("Reign 4")), await use(button("Add a field"))),
  "a new kind's page": async () => (await universe(), await use(button("New kind of relationship"))),
  "a new kind begun": async () => (await universe(), await use(button("New kind of relationship")), await use(button(/^Maud is the parent of/))),
  "a kind's review": async () => (await universe(), await use(button("Reign 4")), fireEvent.change(screen.getByLabelText("Name of this kind"), { target: { value: "Rule" } }), await use(button("Review and apply"))),
  "a relationship's menu": async () => (await openIlse(), fireEvent.contextMenu(screen.getByRole("region", { name: "Relationships" }).querySelector("li.rel")!)),
  "a relationship being edited": async () => {
    await openIlse();
    await use(button("Edit"));
    await use(screen.getAllByRole("button", { name: /^Edit: ruled by/ })[0]);
  },
  "adding a relationship": async () => {
    await openIlse();
    await use(button("Edit"));
    screen.getByRole("combobox", { name: "How is it related?" }).focus();
    await settle();
    expect(screen.getByRole("option", { name: /^rules/ })).toBeTruthy();
  },
  "a new kind made while adding": async () => {
    await openIlse();
    await use(button("Edit"));
    const how = screen.getByRole("combobox", { name: "How is it related?" });
    how.focus();
    fireEvent.change(how, { target: { value: "hates" } });
    fireEvent.keyDown(how, { key: "Enter" });
    fireEvent.change(screen.getByRole("combobox", { name: "Who?" }), { target: { value: "sa" } });
    await settle();
    expect(screen.getByRole("textbox", { name: "How it reads the other way" })).toBeTruthy();
  },
  "the chart of ties": async () => {
    await openIlse();
    await use(button("Show as a chart"));
    fireEvent.keyDown(document.querySelector(".ties-at")!, { key: "ArrowUp" });
    expect(screen.getByRole("complementary", { name: "Chosen" })).toBeTruthy();
  },
  "the ties as a list": async () => (await openIlse(), await use(button("Show as a chart")), await use(button("List"))),
  "the saved views of a chart": async () => (await openIlse(), await use(button("Show as a chart")), await use(button("Saved views"))),
  "saving a view of a chart": async () => (await openIlse(), await use(button("Show as a chart")), await use(button("Saved views")), await use(screen.getByRole("menuitem", { name: "Save this view…" }))),
  "the menu on a chart of ties": async () => (await openIlse(), await use(button("Show as a chart")), fireEvent.contextMenu(document.querySelector(".ties-at")!)),
  "an entry in a narrow window": async () => (atWidth(900), await openIlse()),
  "an entry's facts": async () => (await openIlse(), await use(button("Facts"))),
  "an entry's facts being filled in": async () => (await openIlse(), await use(button("Facts")), await use(button("Edit"))),
  "the contents, opened": async () => {
    chapters = "\n\n## Reign\n\n### Early years\n\nText.\n\n## Exile\n\nText.";
    await openIlse();
    await use(button("Contents"));
    expect(screen.getByRole("navigation", { name: "Contents" })).toBeTruthy();
  },
  "the contents beside the text": async () => {
    chapters = "\n\n## Reign\n\n### Early years\n\nText.\n\n## Exile\n\nText.";
    Object.defineProperty(HTMLElement.prototype, "offsetWidth", { configurable: true, get: () => 1000 });
    await openIlse();
    Reflect.deleteProperty(HTMLElement.prototype, "offsetWidth");
    expect(document.querySelector(".contents.beside")).toBeTruthy();
  },
  "the sidebar drawer": async () => (atWidth(500), await universe(), await use(button("Sidebar"))),
  "the folders": async () => (await openFolder()),
  "a folder's menu": async () => (await openFolder(), fireEvent.contextMenu(button("Crown 1"))),
  "a folder being named": async () => (await openFolder(), await use(button("New folder"))),
  "the places to move to": async () => (await openFolder(), fireEvent.contextMenu(button("Saltmarch")), await use(screen.getByRole("menuitem", { name: "Move to folder…" }))),
  "a selection among the folders": async () => (await openFolder(), fireEvent.click(button("Saltmarch"), { ctrlKey: true }), expect(screen.getByText("1 entry selected")).toBeTruthy()),
  "the folders in a drawer": async () => (atWidth(480), (withFolders = true), await universe(), await use(button("Sidebar"))),
  "a file that was refused": async () => {
    await openIlse();
    await use(button("Edit"));
    fireEvent.change(screen.getByLabelText("Pictures and files to add"), { target: { files: [new File(["x"], "setup.exe")] } });
    await waitFor(() => expect(screen.getByText(/was not added/)).toBeTruthy());
  },
  "a picture shown large": async () => (await openIlse(), await use(button("View large: The harbour")), screen.getByRole("dialog", { name: "The harbour" })),
  "a picture's menu over the large view": async () => (await openIlse(), await use(button("View large: The harbour")), fireEvent.contextMenu(screen.getByRole("dialog")), screen.getByRole("menu")),
  "the question before deleting unused files": async () => (await universe(), fireEvent.click(screen.getByLabelText("Pick draft.pdf")), await use(button("Delete…")), screen.getByRole("dialog")),
  "a universe being renamed": async () => (await universe(), await use(button("Rename universe"))),
  "a universe card being renamed": async () => {
    render(<App />);
    await settle();
    fireEvent.contextMenu(document.querySelector(".universe-card")!);
    await use(screen.getByRole("menuitem", { name: "Rename…" }));
  },
  "the question about unapplied changes": async () => {
    await universe();
    fireEvent.click(screen.getByRole("button", { name: "New kind of relationship" }));
    await settle();
    fireEvent.click(button(/^Start from nothing/));
    fireEvent.change(screen.getByLabelText("Name of this kind"), { target: { value: "Oath" } });
    await use(button("Close universe"));
    expect(screen.getByRole("dialog")).toBeTruthy();
  },
  "the right-click menu": async () => (await openIlse(), fireEvent.contextMenu(page())),
  "a tab's menu": async () => (await openIlse(), fireEvent.contextMenu(within(openPages()).getByRole("button", { name: "Ilse Varn" }))),
};
for (const [name, show] of Object.entries(screens))
  test(`the checker finds nothing on ${name}`, async () => {
    await show();
    await settle();
    expect(await problems()).toEqual([]);
  });

test("the_checker_sees_the_copy_of_the_entries_on_the_overview", async () => {
  await universe();
  expect(screen.getByRole("region", { name: "Entries as files" }).textContent).toContain("Oren.md");
});

test("the_page_gets_the_focus_when_what_had_it_is_gone", async () => {
  await universe();
  expect(document.activeElement).toBe(page());
  await use(button("2 People"));
  expect(document.activeElement).toBe(page());
  expect(page().getAttribute("aria-label")).toBe("People");
  await use(screen.getAllByRole("button", { name: /^Ilse Varn/ }).at(-1)!);
  await use(button("Edit"));
  expect(document.activeElement).toBe(screen.getByLabelText("Name"));
  await use(button("Done"));
  expect(document.activeElement).toBe(page());
  await use(button("Close People"));
  expect(document.activeElement).toBe(page());
});

test("the_focus_is_not_lost_between_entries_or_with_a_used_button", async () => {
  await openIlse();
  await use(screen.getAllByRole("button", { name: "Saltmarch" }).at(-1)!); // under Linked from
  expect(page().getAttribute("aria-label")).toBe("Saltmarch");
  expect(document.activeElement).toBe(page());
  await use(button("Edit"));
  await use(button("Remove alias Owl"));
  expect(document.activeElement).toBe(screen.getByLabelText("Add alias"));
  await use(button("Remove Saltmarch"));
  expect(document.activeElement).toBe(screen.getByLabelText("friends"));
  await use(button("Done"));
  salt.archived = true;
  try {
    await use(button("Archive"));
    expect(button("Delete permanently")).toBeTruthy();
    expect(document.activeElement).toBe(page());
  } finally {
    salt.archived = false;
  }
});

test("a_link_popup_takes_no_focus_from_someone_typing", async () => {
  ilse.body_md += "\n\nAlso [the site](https://example.org).";
  await editText();
  screen.getByLabelText("Name").focus();
  const before = document.activeElement;
  fireEvent.click([...document.querySelectorAll(".doc [data-href]")].at(-1)!);
  expect(button("Unlink")).toBeTruthy();
  expect(document.activeElement).toBe(before);
  const name = screen.getByLabelText<HTMLInputElement>("Name");
  name.focus();
  fireEvent.scroll(page());
  expect(screen.queryByRole("button", { name: "Unlink" })).toBeNull();
  expect(document.activeElement).toBe(name);
});

test("opening_from_the_sidebar_keeps_the_focus_there_and_says_what_opened", async () => {
  await openIlse();
  const line = within(screen.getByRole("navigation", { name: "Encyclopedia" })).getByRole("button", { name: "Saltmarch" });
  await use(line);
  expect(document.activeElement).toBe(line);
  expect(line.getAttribute("aria-current")).toBe("page");
  expect(within(openPages()).getByRole("button", { name: "Saltmarch", current: "page" })).toBeTruthy();
  expect(screen.getByText("Saltmarch is open").getAttribute("aria-live")).toBe("polite");
});

test("the_first_stop_skips_to_the_page_and_a_search_hit_goes_there", async () => {
  await universe();
  const all = [...document.querySelectorAll<HTMLElement>("button, input, select, a[href], [tabindex='0']")];
  expect(all[0].textContent).toBe("Skip to the page");
  await use(all[0]);
  expect(document.activeElement).toBe(page());
  await use(button(/^Search everything/));
  fireEvent.change(screen.getByRole("combobox", { name: "Search everything" }), { target: { value: "salt" } });
  fireEvent.click(await screen.findByRole("option", { name: /Saltmarch/ }));
  await settle();
  expect(document.activeElement).toBe(page());
  expect(page().getAttribute("aria-label")).toBe("Saltmarch");
});

test("deleting_keeps_the_focus_inside_and_esc_gives_it_back", async () => {
  refused = true;
  ilse.archived = true;
  try {
    await openIlse();
    const opener = button("Delete permanently");
    await use(opener);
    const dialog = screen.getByRole("dialog");
    expect(document.activeElement?.textContent).toBe("Cancel");
    fireEvent.keyDown(document.activeElement!, { key: "Tab" });
    expect(document.activeElement?.textContent).toBe("Delete");
    fireEvent.keyDown(document.activeElement!, { key: "Tab" });
    expect(document.activeElement?.textContent).toBe("Cancel");
    await use(within(dialog).getByRole("button", { name: "Delete" }));
    expect(document.activeElement?.textContent).toBe("Close");
    expect(screen.getByRole("alert").textContent).toMatch(/still refer to it/);
    fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);
  } finally {
    ilse.archived = false;
  }
});

test("the_review_of_a_type_takes_the_focus_and_esc_gives_it_back", async () => {
  await screens["a type's review"]();
  expect(document.activeElement).toBe(screen.getByRole("dialog", { name: "Review changes" }));
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(document.activeElement).toBe(button("Review and apply"));
});

test("a_kinds_review_takes_the_focus_and_esc_gives_it_back", async () => {
  await screens["a kind's review"]();
  expect(document.activeElement).toBe(screen.getByRole("dialog", { name: "Review changes" }));
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(document.activeElement).toBe(button("Review and apply"));
});

test("a_box_with_a_problem_says_so", async () => {
  await screens["an entry being edited"]();
  const box = await waitFor(() => {
    const motto = screen.getByLabelText(/^motto/);
    expect(motto.getAttribute("aria-invalid")).toBe("true");
    return motto;
  });
  expect(document.getElementById(box.getAttribute("aria-describedby")!)!.textContent).toBe("motto is required");
  expect(box.getAttribute("aria-required")).toBe("true");
  const from = screen.getByLabelText("From");
  expect(document.getElementById(from.getAttribute("aria-describedby")!)!.textContent).toMatch(/Your words are kept/);
});

test("home_and_end_reach_the_ends_of_the_menu", async () => {
  await screens["the right-click menu"]();
  const items = screen.getAllByRole("menuitem");
  fireEvent.keyDown(document.activeElement!, { key: "End" });
  expect(document.activeElement).toBe(items.at(-1));
  fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
  expect(document.activeElement).toBe(items[0]);
  fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
  expect(document.activeElement).toBe(items.at(-1));
  fireEvent.keyDown(document.activeElement!, { key: "Home" });
  expect(document.activeElement).toBe(items[0]);
});
