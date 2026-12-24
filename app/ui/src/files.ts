import { useEffect, useReducer, useRef, useState } from "react";
import { type Attachment, attach, changes, type Entry, errorMessage, getEntry, setAttachments } from "./api";
import { type Status, transient } from "./EntryEditor";
import { T } from "./texts";
import { ONE_SAVE } from "./undo";

/** What an edit makes of the list. `after`: it is a save of its own, and this is told once it is done. */
type Edit = { to: (list: Attachment[]) => Attachment[]; after?: () => void };
type Upload = { key: number; id: string; file: File; done?: Done };
/** Told of each file once it is stored: its checksum, or null if it wasn't or can't be drawn. */
type Done = (file: File, sha: string | null) => void;
/** What the author must hear about: a file that wasn't added, or that is gone. */
export type Note = { name: string; text: string };
type State = { name: string; timeline: string; list: Attachment[]; edits: Edit[]; timer?: ReturnType<typeof setTimeout>; added: number; notes: Note[]; problem: string | null; saved: boolean };

const SAVE_DELAY = 500;
const RETRY_DELAY = 3000;
const none: State = { name: "", timeline: "", list: [], edits: [], added: 0, notes: [], problem: null, saved: false };
const same = (a: Attachment[], b: Attachment[]) => a.length === b.length && a.every((x, i) => x.sha256 === b[i].sha256 && x.caption === b[i].caption && x.in_box === b[i].in_box && JSON.stringify(x.framing) === JSON.stringify(b[i].framing));

type On = {
  /** A write begins. */
  writing: () => void;
  /** Something about entry `id` that its page also says. */
  away: (id: string, text: string) => void;
  /** Saves the text, so that a removal is no part of the same step. */
  flush: () => Promise<void>;
};

/**
 * Pictures and files of the universe's entries, for as long as it is open: a file is stored to the end whatever
 * page is open meanwhile. One write at a time, changes before files that still wait. The core takes an entry's
 * list as a whole, so an edit is kept as what it does and is applied to the list as it stands when its turn
 * comes: a file added since is never lost.
 */
function newFiles(render: () => void, on: () => On) {
  const states = new Map<string, State>();
  const of = (id: string) => states.get(id) ?? states.set(id, { ...none }).get(id)!;
  let uploads: Upload[] = [];
  let first: (() => Promise<void>)[] = [];
  let running: Promise<void> | null = null;
  let keys = 0;
  /** Counts what changed a list, for whoever was reading it meanwhile. */
  let wrote = 0;

  const note = (id: string, name: string, text: string, away: string) => {
    const s = of(id);
    s.notes = [...s.notes, { name, text }];
    on().away(id, away);
  };
  const put = (id: string, list: Attachment[]) => {
    of(id).list = list;
    wrote++;
    render();
  };
  const store = async (u: Upload) => {
    const s = of(u.id);
    let sha: string | null = null;
    on().writing();
    try {
      const before = s.list.length;
      const { list, sha256 } = await attach(u.id, u.file);
      if (list.find((a) => a.sha256 === sha256)?.picture) sha = sha256;
      if (list.length > before) s.added++;
      // One that goes into the text may well be here already.
      else if (!u.done || !sha) s.notes = [...s.notes, { name: u.file.name, text: T.files.already }];
      s.saved = true;
      put(u.id, list);
    } catch (err) {
      note(u.id, u.file.name, T.files.notAdded(errorMessage(err).replace(/\.$/, "")), T.files.notAddedTo(u.file.name, s.name));
    }
    uploads = uploads.filter((x) => x !== u);
    render();
    u.done?.(u.file, sha);
  };
  const pump = () =>
    (running ??= (async () => {
      for (;;) {
        const next = first.shift();
        if (next) await next();
        else if (uploads.length) await store(uploads[0]);
        else return void (running = null);
      }
    })());
  /** Runs `job` with no other write to a list under way. */
  const alone = <R,>(job: () => Promise<R>) =>
    new Promise<R>((done, failed) => {
      first.push(() => job().then(done, failed));
      void pump();
    });

  const write = async (id: string) => {
    const s = of(id);
    clearTimeout(s.timer);
    try {
      while (s.edits.length) {
        const { after } = s.edits[0];
        if (after) {
          await on().flush();
          await new Promise((r) => setTimeout(r, ONE_SAVE - (Date.now() - changes.at())));
        }
        on().writing();
        const entry = await getEntry(s.timeline, id);
        if (entry) {
          const now = entry.attachments ?? [];
          // What was typed since the save began goes along, up to a step of its own.
          const next = s.edits.findIndex((e, i) => i > 0 && (after || e.after));
          const batch = next < 0 ? s.edits : s.edits.slice(0, next);
          const wanted = batch.reduce((list, e) => e.to(list), now);
          const list = same(wanted, now) ? now : await setAttachments(id, now.map((a) => a.sha256), wanted.map(({ sha256, caption, in_box, framing }) => ({ sha256, caption, in_box, framing })));
          s.edits = s.edits.slice(batch.length);
          s.saved = true;
          put(id, list);
        } else s.edits = []; // Deleted for good: there is nothing left to change.
        s.problem = null;
        after?.();
      }
    } catch (err) {
      if (!s.problem) on().away(id, T.files.notSavedOf(s.name));
      s.problem = errorMessage(err);
      if (transient(err)) s.timer = setTimeout(() => void save(id), RETRY_DELAY);
    }
    render();
  };
  const save = (id: string) => (of(id).edits.length ? alone(() => write(id)) : Promise.resolve());
  const edit = (timeline: string, id: string, to: Edit["to"], after?: () => void) => {
    const s = of(id);
    s.timeline = timeline;
    s.edits = [...s.edits, { to, after }];
    clearTimeout(s.timer);
    if (after) void save(id);
    else s.timer = setTimeout(() => void save(id), SAVE_DELAY);
    render();
  };
  const pending = (id: string) => !!states.get(id)?.edits.length;
  const coming = (id: string) => uploads.filter((u) => u.id === id);

  return {
    of: (id: string): State => states.get(id) ?? none,
    /** As it will be once everything is saved. */
    list: (id: string) => (states.get(id) ?? none).edits.reduce((list, e) => e.to(list), (states.get(id) ?? none).list),
    /** Files that are being stored or wait for it. */
    coming,
    busy: () => uploads.length > 0,
    /** The names of the entries with something that isn't stored or saved. */
    unsavedIn: () => [...states].flatMap(([id, s]) => (s.edits.length || coming(id).length ? [s.name] : [])),
    problems: () => [...states.values()].flatMap((s) => (s.problem ? [`${s.name}: ${s.problem}`] : [])).join(" "),
    pending,
    /** What the page says of its saves, with the text's own state. */
    status: (id: string, text: Status): Status =>
      text === "error" || states.get(id)?.problem ? "error" : pending(id) || coming(id).length ? "saving" : text === "idle" && states.get(id)?.saved ? "saved" : text,
    /** The entry, read again if its list changed while it was being read. */
    load: async (timeline: string, id: string): Promise<Entry | null> => {
      for (;;) {
        const n = wrote;
        const entry = await getEntry(timeline, id);
        if (n !== wrote) continue;
        if (entry) {
          Object.assign(of(id), { list: entry.attachments ?? [], name: entry.name });
          render();
        }
        return entry;
      }
    },
    put,
    /** Tells of files an undo or a restore couldn't bring back. */
    gone: (id: string, names: string[] | undefined) => {
      of(id).added = 0;
      for (const name of names ?? []) note(id, name, T.files.gone, `${name} ${T.files.gone}`);
      render();
    },
    dismiss: (id: string) => {
      of(id).notes = [];
      render();
    },
    add: (id: string, picked: File[], done?: Done) => {
      if (!coming(id).length) Object.assign(of(id), { added: 0, notes: [] });
      uploads = [...uploads, ...picked.map((file) => ({ key: ++keys, id, file, done }))];
      if (picked.length) void pump();
      render();
    },
    caption: (timeline: string, id: string, sha: string, caption: string) => edit(timeline, id, (list) => list.map((a) => (a.sha256 === sha ? { ...a, caption } : a))),
    /** Whether a picture stands in the fact box, or where in its frame there. */
    show: (timeline: string, id: string, sha: string, how: Partial<Pick<Attachment, "in_box" | "framing">>) => {
      edit(timeline, id, (list) => list.map((a) => (a.sha256 === sha ? { ...a, ...how } : a)));
      void save(id);
    },
    /** Pictures and files are shown apart, so each goes past its own kind; `inBox`: past the next in the fact box. */
    move: (timeline: string, id: string, sha: string, by: 1 | -1, inBox = false) =>
      edit(timeline, id, (list) => {
        const what = list.find((a) => a.sha256 === sha);
        const kind = list.filter((a) => a.picture === what?.picture && (a.in_box || !inBox));
        const past = what && kind[kind.indexOf(what) + by];
        if (!past) return list;
        const rest = list.filter((a) => a !== what);
        rest.splice(list.indexOf(past), 0, what);
        return rest;
      }),
    /** Adds a picture that is stored already, as it is known from another entry. */
    keep: (timeline: string, id: string, sha256: string) => {
      const it: Attachment = { sha256, name: "", caption: "", picture: true, kind: "", bytes: 0, width: 0, height: 0, in_box: false, framing: {} };
      edit(timeline, id, (list) => (list.some((a) => a.sha256 === sha256) ? list : [...list, it]));
      void save(id);
    },
    remove: (timeline: string, id: string, sha: string, removed: () => void) => edit(timeline, id, (list) => list.filter((a) => a.sha256 !== sha), removed),
    save,
    alone,
    /** Everything stored and saved, or refused. */
    settled: async () => {
      for (const id of states.keys()) void save(id);
      while (running) await running;
    },
    /** The universe is closed: what still waits must not go into the next one. */
    stop: () => {
      uploads = [];
      first = [];
      for (const s of states.values()) {
        clearTimeout(s.timer);
        s.edits = [];
      }
    },
  };
}
export type Files = ReturnType<typeof newFiles>;

export function useFiles(on: On): Files {
  const [, render] = useReducer((n: number) => n + 1, 0);
  const now = useRef(on);
  now.current = on;
  const [files] = useState(() => newFiles(render, () => now.current));
  useEffect(() => files.stop, []);
  return files;
}
