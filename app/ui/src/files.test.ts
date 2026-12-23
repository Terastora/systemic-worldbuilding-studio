import { act, renderHook } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { Attachment, AttachmentEdit } from "./api";
import { useFiles } from "./files";

// A small stand-in for the core: each entry's list, and answers that can be held back.
let lists: Record<string, Attachment[]>;
let holds: Record<string, Promise<void>>;
let refuse: Record<string, unknown>;
const file = (sha256: string, more: Partial<Attachment> = {}): Attachment => ({ sha256, name: `${sha256}.png`, caption: "", picture: true, kind: "PNG", bytes: 1, width: 4, height: 3, in_box: false, framing: {}, ...more });
const calls: string[] = [];
const invoke = vi.fn(async (cmd: string, args: Record<string, unknown> | Uint8Array) => {
  if (cmd === "attach") {
    const [id, name] = JSON.parse(new TextDecoder().decode(args as Uint8Array).split("\n")[0]) as string[];
    calls.push(`attach ${id} ${name}`);
    await holds[name];
    if (refuse[name]) throw refuse[name];
    const sha = name.split(".")[0];
    if (!lists[id].some((a) => a.sha256 === sha)) lists[id] = [...lists[id], file(sha, { name })];
    return { sha256: sha, list: lists[id] };
  }
  const a = args as { id: string; known: string[]; list: AttachmentEdit[] };
  if (cmd === "get_entry") {
    const now = lists[a.id];
    await holds.get;
    return now ? { id: a.id, name: a.id, attachments: now } : null;
  }
  calls.push(`set ${a.id} ${a.list.map((x) => x.sha256 + (x.caption && `:${x.caption}`)).join(" ")}`);
  if (refuse.set) throw refuse.set;
  // As the core does it: only what the page knew of can be removed.
  const unknown = lists[a.id].filter((y) => !a.known.includes(y.sha256));
  lists[a.id] = [...a.list.map((x) => ({ ...lists[a.id].find((y) => y.sha256 === x.sha256)!, caption: x.caption })), ...unknown];
  return lists[a.id];
});
vi.mock("@tauri-apps/api/core", () => ({ invoke: (c: string, a: Record<string, unknown>) => invoke(c, a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const picked = (...names: string[]) => names.map((n) => new File(["x"], n));
const hold = (what: string) => {
  let go = () => {};
  holds[what] = new Promise((r) => (go = r));
  return () => act(async () => (delete holds[what], go()));
};
const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 20))));
const on = { writing: vi.fn(), away: vi.fn(), flush: vi.fn(async () => {}) };
const start = async (...ids: string[]) => {
  const hook = renderHook(() => useFiles(on));
  await act(async () => void (await Promise.all(ids.map((id) => hook.result.current.load("canon", id)))));
  return { ...hook, files: hook.result.current };
};
const shown = (files: ReturnType<typeof useFiles>, id = "a") => files.list(id).map((x) => x.sha256 + (x.caption && `:${x.caption}`));

beforeEach(() => {
  vi.clearAllMocks();
  lists = { a: [file("one"), file("two")], b: [] };
  holds = {};
  refuse = {};
  calls.length = 0;
});

test("files_are_stored_one_after_another_and_a_refused_one_is_named_while_the_others_stay", async () => {
  const { files } = await start("a");
  const go = hold("three.png");
  refuse["setup.exe"] = { kind: "Refused", message: "Programs can't be attached" };
  act(() => files.add("a", picked("three.png", "setup.exe", "four.png")));
  await settle();
  expect(calls).toEqual(["attach a three.png"]);
  expect(files.coming("a").map((u) => u.file.name)).toEqual(["three.png", "setup.exe", "four.png"]);
  await go();
  await settle();
  expect(shown(files)).toEqual(["one", "two", "three", "four"]);
  expect(files.coming("a")).toEqual([]);
  expect(files.of("a")).toMatchObject({ added: 2, notes: [{ name: "setup.exe", text: "was not added. Programs can't be attached." }] });
});

test("a_file_that_is_too_large_or_cannot_be_read_is_refused_in_the_page", async () => {
  const { files } = await start("a");
  const [huge, folder] = picked("huge.pdf", "folder");
  Object.defineProperty(huge, "size", { value: 40 * 1024 * 1024 + 1 });
  huge.arrayBuffer = vi.fn();
  folder.arrayBuffer = () => Promise.reject(new DOMException("gone", "NotFoundError"));
  act(() => files.add("a", [huge, folder]));
  await settle();
  expect(huge.arrayBuffer).not.toHaveBeenCalled();
  expect(calls).toEqual([]);
  expect(files.of("a").notes.map((n) => `${n.name} ${n.text}`)).toEqual([
    "huge.pdf was not added. It is larger than 40 MB.",
    "folder was not added. It can't be read. If it is a folder, add the files in it.",
  ]);
});

test("a_change_made_while_a_file_is_being_stored_never_loses_that_file", async () => {
  const { files } = await start("a");
  const go = hold("three.png");
  act(() => files.add("a", picked("three.png")));
  await settle();
  act(() => files.caption("canon", "a", "one", "Harbour"));
  act(() => files.move("canon", "a", "two", -1));
  expect(shown(files)).toEqual(["two", "one:Harbour"]);
  void files.save("a");
  await settle();
  expect(calls).toEqual(["attach a three.png"]);
  await go();
  await settle();
  expect(calls).toEqual(["attach a three.png", "set a two one:Harbour three"]);
  expect(shown(files)).toEqual(["two", "one:Harbour", "three"]);
});

test("changes_go_before_files_that_still_wait", async () => {
  const { files } = await start("a");
  const go = hold("three.png");
  act(() => files.add("a", picked("three.png", "four.png")));
  act(() => files.caption("canon", "a", "one", "x"));
  void files.save("a");
  await go();
  await settle();
  expect(calls).toEqual(["attach a three.png", "set a one:x two three", "attach a four.png"]);
});

test("typing_saves_once_it_stops_and_what_is_typed_during_a_save_is_saved_after_it", async () => {
  const { files } = await start("a");
  for (const text of ["H", "Ha", "Har"]) act(() => files.caption("canon", "a", "one", text));
  expect(files.pending("a")).toBe(true);
  const go = hold("get");
  act(() => void files.save("a"));
  await settle();
  act(() => files.caption("canon", "a", "one", "Harb"));
  await go();
  await settle();
  expect(shown(files)).toEqual(["one:Harb", "two"]);
  expect(calls).toEqual(["set a one:Harb two"]);
  expect(files.pending("a")).toBe(false);
});

test("a_removal_is_a_step_of_its_own_and_is_told_once_it_is_saved", async () => {
  const { files } = await start("a");
  const removed = vi.fn(() => calls.push("told"));
  act(() => files.caption("canon", "a", "two", "x"));
  act(() => files.remove("canon", "a", "one", removed));
  expect(shown(files)).toEqual(["two:x"]);
  const began = Date.now();
  await act(() => files.settled());
  expect(calls).toEqual(["set a one two:x", "set a two:x", "told"]);
  // Changes closer together than the core's one save would be undone together.
  expect(Date.now() - began).toBeGreaterThanOrEqual(500);
  expect(on.flush).toHaveBeenCalled();
});

test("a_change_that_could_not_be_saved_stays_is_said_and_can_be_tried_again", async () => {
  const { files } = await start("a");
  refuse.set = { kind: "Refused", message: "The disk is full" };
  act(() => files.caption("canon", "a", "one", "x"));
  await act(() => files.settled());
  expect(shown(files)).toEqual(["one:x", "two"]);
  expect(files.of("a").problem).toBe("The disk is full");
  expect(files.pending("a")).toBe(true);
  expect(files.status("a", "saved")).toBe("error");
  refuse = {};
  await act(() => files.save("a"));
  expect(files.of("a").problem).toBeNull();
  expect(lists.a[0].caption).toBe("x");
  expect(files.status("a", "idle")).toBe("saved");
});

test("another_entrys_page_never_gets_what_belongs_to_the_one_left", async () => {
  const { files } = await start("a", "b");
  const go = hold("three.png");
  act(() => files.add("a", picked("three.png", "setup.exe")));
  refuse["setup.exe"] = new Error("No");
  await settle();
  await act(async () => void (await files.load("canon", "b")));
  await go();
  await settle();
  expect(shown(files, "b")).toEqual([]);
  expect(shown(files)).toEqual(["one", "two", "three"]);
  expect(files.of("b").notes).toEqual([]);
  expect(on.away).toHaveBeenCalledWith("a", "setup.exe was not added to a. Open it to see why.");
});

test("an_entry_read_while_a_file_was_being_stored_is_read_again", async () => {
  const { files } = await start("a");
  const go = hold("get");
  let read: { attachments: Attachment[] } | null = null;
  act(() => void files.load("canon", "a").then((e) => (read = e)));
  act(() => files.add("a", picked("three.png")));
  await settle();
  expect(read).toBeNull();
  await go();
  await settle();
  expect(read!.attachments.length).toBe(3);
  expect(shown(files)).toEqual(["one", "two", "three"]);
});

test("what_must_not_be_disturbed_runs_between_files", async () => {
  const { files } = await start("a", "b");
  const go = hold("three.png");
  act(() => files.add("b", picked("three.png", "four.png")));
  const undone = files.alone(async () => void calls.push("undo"));
  await settle();
  expect(calls).toEqual(["attach b three.png"]);
  await go();
  await act(() => undone);
  await settle();
  expect(calls).toEqual(["attach b three.png", "undo", "attach b four.png"]);
  await expect(files.alone(() => Promise.reject(new Error("no")))).rejects.toThrow("no");
});

test("a_deleted_entry_has_nothing_left_to_save_and_a_closed_universe_gets_no_more_files", async () => {
  const { files, unmount } = await start("a");
  act(() => files.caption("canon", "a", "one", "x"));
  lists.a = undefined as never;
  await act(() => files.settled());
  expect(files.pending("a")).toBe(false);
  expect(calls).toEqual([]);
  const go = hold("three.png");
  act(() => files.add("b", picked("three.png", "four.png")));
  await settle();
  unmount();
  await go();
  await settle();
  expect(calls).toEqual(["attach b three.png"]);
});

test("the_same_file_again_is_said_to_be_there", async () => {
  const { files } = await start("a");
  act(() => files.add("a", picked("one.png")));
  await settle();
  expect(files.of("a")).toMatchObject({ added: 0, notes: [{ name: "one.png", text: "is here already." }] });
});

test("pictures_and_files_each_keep_their_own_order", async () => {
  lists.a = [file("one"), file("doc", { picture: false }), file("two"), file("txt", { picture: false })];
  const { files } = await start("a");
  act(() => files.move("canon", "a", "two", -1));
  expect(shown(files)).toEqual(["two", "one", "doc", "txt"]);
  act(() => files.move("canon", "a", "doc", 1));
  expect(shown(files)).toEqual(["two", "one", "txt", "doc"]);
  act(() => files.move("canon", "a", "doc", 1));
  expect(shown(files)).toEqual(["two", "one", "txt", "doc"]);
});

test("a_file_that_came_in_another_way_while_a_change_was_sent_stays", async () => {
  const { files } = await start("a");
  on.writing.mockImplementationOnce(() => void setTimeout(() => (lists.a = [...lists.a, file("other")])));
  const go = hold("get");
  files.remove("canon", "a", "one", () => {});
  await act(async () => void (await new Promise((r) => setTimeout(r, 700))));
  await go();
  await settle();
  expect(shown(files)).toEqual(["two", "other"]);
});
