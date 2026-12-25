import { Archive, Calculator as CalculatorIcon, Check, FileClock, Network, Pencil, RotateCcw, Trash2, X } from "lucide-react";
import { type CSSProperties, type ReactNode, type RefObject, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  type Attachment,
  type CanonStatus,
  type DeleteOutcome,
  deleteEntry,
  type Entry,
  type EntryPatch,
  type EntrySummary,
  errorMessage,
  explainCalculation,
  type FieldDef,
  type FieldError,
  type LinkTarget,
  getType,
  type Related,
  type RelationshipPatch,
  updateRelationship,
  listCanonStatuses,
  listLinkTargets,
  setAliases,
  setTags,
  type TypeInfo,
  updateEntry,
} from "./api";
import { KEPT } from "./Attachments";
import type { Calculated } from "./bindings/Calculated";
import type { Explained } from "./bindings/Explained";
import { type ContentsActions, useContents } from "./Contents";
import DateBox, { type DatesOf } from "./DateBox";
import BodyEditor, { SmallText } from "./BodyEditor";
import { Reads } from "./Calculation";
import { keepFocus, useDialogFocus } from "./dialog";
import { hasSides, taken } from "./sideRows";
import { type Lines, RelationshipRow, Sides, type Tied, useLines } from "./Sides";
import FactBox, { type Group, grouped } from "./FactBox";
import { entityHref, escapeLabel } from "./markdown";
import type { FileActions } from "./Attachments";
import { usePicture } from "./pictures";
import type { Pictures } from "./PlacedPicture";
import { named, show } from "./shown";
import Terrain from "./Terrain";
import { Notes, Sources } from "./Notes";
import { leaving } from "./AsOf";
import { MOMENT } from "./Chronology";
import { T } from "./texts";

/** JSON text from the core; a damaged value shows as empty rather than breaking the page. */
export function parse(json: string): Record<string, unknown> {
  try {
    const v = JSON.parse(json);
    return v && typeof v === "object" && !Array.isArray(v) ? v : {};
  } catch {
    return {};
  }
}

export type Linked = { id: string; name: string; archived?: boolean };
/** The same by what the core said with the entry. */
export const linkedIn = (e: Entry | null, id: string): Linked | undefined => {
  const archived = e?.archived_links.find((l) => l.id === id);
  return archived ? { ...archived, archived: true } : e?.links.find((l) => l.id === id);
};

/** What was typed. The core reads it on saving and adds the calendar and, if it was understood, the bounds. */
type DateEnd = { entered: string; calendar?: string; lo?: number; anew?: true };
type Dates = { from?: DateEnd; to?: DateEnd };

const SAVE_DELAY = 500;
const RETRY_DELAY = 3000;
export type Status = "idle" | "saving" | "saved" | "error";
/** A waiting save: of an entry, or (`of`: the page's entry) of one of its relationships, `id` being that one's. */
type Job = { timeline: string; id: string; patch: EntryPatch; of?: undefined; /** Sent apart from the rest, which it would hold back. */ alone?: string } | { timeline: string; id: string; patch: RelationshipPatch; of: string; alone?: undefined };
/** Where an entry or a relationship is, for looking it up. */
const at = (j: { timeline: string; id: string }) => `${j.timeline}|${j.id}`;
/** The page a save belongs to. */
const pageOf = (j: Job) => at({ timeline: j.timeline, id: j.of ?? j.id });
const sameTarget = (a: Job, b: Job) => at(a) === at(b);
const sameSave = (a: Job, b: Job) => sameTarget(a, b) && a.alone === b.alone;
const partName = (part: string) =>
  ({
    name: T.common.name,
    summary: T.common.summary,
    body_md: T.history.article,
    canon_status: T.common.canonStatus,
    dates_meta: `${T.common.from}, ${T.common.to}`,
    box_caption: T.views.boxCaption,
    sources: T.sources.heading,
    author_notes: T.notes.heading,
  })[part] ?? T.type.fields;
/** Errors that may clear up by themselves (a busy disk); anything else is reported and not retried. */
export const transient = (err: unknown) => {
  const kind = err && typeof err === "object" && "kind" in err ? String((err as { kind: unknown }).kind) : "";
  return kind === "" || kind === "Db" || kind === "Io";
};

/**
 * The open entry's draft. Edits show at once and are saved after typing stops, or at once on leaving a
 * field, Done, leaving the page and closing. Saves go one at a time, oldest first, one waiting save per
 * timeline and entry (later edits merged over earlier ones), so an older value never lands after a newer
 * one. A failed save keeps its change under anything typed since and is retried; a save that can't
 * succeed says why. The name waits until its box is left: saving it half-typed would rename links to the
 * half-typed name.
 */
export function useEntryEditor(entry: Entry | null | undefined, timeline: string, onSaved: (e: Entry) => void, onSay: (text: string) => void) {
  const [draft, setDraft] = useState<Entry | null>(null);
  const [editing, setEditing] = useState(false);
  const [status, setStatus] = useState<Status>("idle");
  const [saveError, setSaveError] = useState<string | null>(null);
  const [problems, setProblems] = useState<FieldError[]>([]);
  const [type, setType] = useState<TypeInfo | null>(null);
  const [targets, setTargets] = useState<Record<string, EntrySummary[]>>({});
  const [statuses, setStatuses] = useState<CanonStatus[]>([]);
  const queue = useRef<Job[]>([]);
  const typedName = useRef<(Job & { of?: undefined }) | null>(null);
  const sending = useRef<Job | null>(null);
  /** The save on its way, if nothing in it is wanted any more: a failure of it says nothing. */
  const dropped = useRef<Job | null>(null);
  /** What was refused for good, by relationship: it stays on the page, and goes with the next change to it. */
  const failed = useRef(new Map<string, { job: Job & { of: string }; message: string }>());
  /** Relationships that are gone from a timeline (`timeline|id`): a save of one has nothing to say any more. */
  const gone = useRef(new Set<string>());
  const [, setForgot] = useState(0);
  /** Counts saves, for what has to be read anew after one. */
  const [saves, setSaves] = useState(0);
  /** Counts how often the entry came from the core other than by a save: after an undo, a restore. */
  const [loads, setLoads] = useState(0);
  /** The entries opened so far, as last saved. */
  const known = useRef(new Map<string, Entry>());
  const inFlight = useRef<Promise<void> | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const mounted = useRef(true);
  const shown = useRef<Job | null>(null);
  /** Parts of an entry that were refused for good: they wait on its page, and are tried again with the next change and on leaving. */
  const kept = useRef(new Map<string, Map<string, { value: string; message: string }>>());
  const keptOf = (page: string) => {
    if (!kept.current.has(page)) kept.current.set(page, new Map());
    return kept.current.get(page)!;
  };
  const keptParts = (page: string) => Object.fromEntries([...keptOf(page)].map(([k, { value }]) => [k, value])) as EntryPatch;
  const failedOf = (page: string) => [...failed.current.values()].filter(({ job }) => pageOf(job) === page);
  /** What was typed on a page and is not stored, the newest on top. */
  const typedOn = (page: string): EntryPatch =>
    Object.assign(keptParts(page), ...[sending.current, ...queue.current].filter((j) => j && j.of === undefined && at(j) === page).map((j) => j!.patch));
  /** Tells what was refused of a page that is not open; what is still on its way speaks for itself. */
  const tellAway = (page: string) => {
    if (!mounted.current || (shown.current && at(shown.current) === page)) return;
    const waits = (target: string, k: string) => queue.current.some((j) => at(j) === target && k in j.patch);
    const parts = [...keptOf(page).keys()].filter((k) => !waits(page, k)).map(partName);
    if (failedOf(page).length) parts.push(T.relationships.heading);
    onSayRef.current(T.entry.notSavedIn(named(known.current.get(page)?.name ?? ""), parts));
  };
  const savedRef = useRef(onSaved);
  savedRef.current = onSaved;
  const onSayRef = useRef(onSay);
  onSayRef.current = onSay;

  /** Adds a change to the waiting save for its timeline and entry; `under` keeps newer waiting values on top. */
  const enqueue = (job: Job, under = false) => {
    if (under) {
      // Whatever waits is newer, also if it goes in another save.
      const newer = queue.current.filter((j) => sameTarget(j, job)).flatMap((j) => Object.keys(j.patch));
      const patch = Object.fromEntries(Object.entries(job.patch).filter(([k]) => !newer.includes(k)));
      if (!Object.keys(patch).length) return;
      job = { ...job, patch } as Job;
    } else {
      // An older value that waits in another save of the same entry would land after this one.
      for (const j of queue.current.filter((j) => sameTarget(j, job) && !sameSave(j, job)))
        j.patch = Object.fromEntries(Object.entries(j.patch).filter(([k]) => !(k in job.patch)));
      queue.current = queue.current.filter((j) => Object.keys(j.patch).length);
    }
    const i = queue.current.findIndex((j) => sameSave(j, job));
    if (i < 0) queue.current.push(job);
    else {
      const waiting = queue.current[i].patch;
      queue.current[i] = { ...job, patch: { ...waiting, ...job.patch } } as Job;
    }
  };
  /** Adds a change to the open entry. What was refused goes apart, so that one bad value never holds back good ones. */
  const send = (job: Job & { of?: undefined }) => {
    const parts = Object.entries(job.patch) as [string, string][];
    const bad = keptOf(at(job));
    const good = parts.filter(([k]) => !bad.has(k));
    if (good.length) enqueue({ ...job, patch: Object.fromEntries(good) });
    for (const [k, v] of parts) if (bad.has(k)) bad.get(k)!.value = v;
    for (const [k, v] of Object.entries(keptParts(at(job)))) enqueue({ ...job, patch: { [k]: v }, alone: k });
  };
  /** Sends every waiting save, one at a time; resolves when the queue is empty or a save is left to retry. */
  const flush = async (): Promise<void> => {
    clearTimeout(timer.current);
    while (inFlight.current) await inFlight.current;
    const job = queue.current.shift();
    if (!job) return;
    let retry = false;
    sending.current = job;
    inFlight.current = (async () => {
      if (mounted.current) setStatus("saving");
      try {
        if (job.of !== undefined) {
          await updateRelationship(job.timeline, job.of, job.id, job.patch);
          // Says nothing about the entry's own save. A refused part that this save didn't carry stays.
          const was = failed.current.get(at(job));
          if (was) {
            const rest = Object.fromEntries(Object.entries(was.job.patch).filter(([k]) => !(k in job.patch)));
            if (Object.keys(rest).length) failed.current.set(at(job), { ...was, job: { ...was.job, patch: rest } });
            else failed.current.delete(at(job));
          }
          if (mounted.current) setSaves((n) => n + 1);
          return;
        }
        const saved = await updateEntry(job.timeline, job.id, job.patch);
        const bad = keptOf(at(job));
        const here = !!shown.current && sameTarget(job, shown.current);
        // Unless something else has been typed there since.
        for (const [k, v] of Object.entries(job.patch)) if (bad.get(k)?.value === v) bad.delete(k);
        if (mounted.current && here) {
          setProblems((p) => [...p.filter((x) => x.key === "name"), ...saved.problems]);
          // What the text's editor can't write is not in any save.
          setSaveError((m) => (m === T.body.cannotWrite ? m : null));
        }
        const newer = queue.current.some((j) => sameTarget(j, job)) || bad.size > 0;
        // How a date was understood comes with its own save, also while something else waits or was refused. Asked now:
        // when React takes the new draft, the next save has left the queue.
        const waits = (k: string) => bad.has(k) || queue.current.some((j) => sameTarget(j, job) && k in j.patch);
        const [datesWait, valuesWait] = [waits("dates_meta"), waits("attributes")];
        if (mounted.current && here) {
          // The core finds the text's links, and renames this entry's links to itself.
          const { links, archived_links, attributes, dates_meta, dates_unread, box_caption, body_md, name, calculated } = saved.entry;
          const label = (n: string) => `[${n}](${entityHref(job.id)}`;
          const old = known.current.get(at(job))?.name ?? "";
          const renamed = (text: string) => [old, escapeLabel(old)].reduce((t, n) => t.replaceAll(label(n), () => label(escapeLabel(name))), text);
          // Text typed since the save left still has the old name in those links.
          const inValues = (json: string) => (json.includes(entityHref(job.id)) ? JSON.stringify(Object.fromEntries(Object.entries(parse(json)).map(([k, v]) => [k, typeof v === "string" ? renamed(v) : v]))) : json);
          for (const { patch } of queue.current.filter((j) => sameTarget(j, job)) as { patch: EntryPatch }[]) {
            if (patch.body_md) patch.body_md = renamed(patch.body_md);
            if (patch.box_caption) patch.box_caption = renamed(patch.box_caption);
            if (patch.attributes) patch.attributes = inValues(patch.attributes);
          }
          for (const [k, part] of bad) if (k === "attributes") part.value = inValues(part.value);
            else if (k === "body_md" || k === "box_caption") part.value = renamed(part.value);
          setDraft((d) => (d && d.id === job.id ? { ...d, links, archived_links, calculated, ...(newer ? { body_md: renamed(d.body_md), box_caption: renamed(d.box_caption), attributes: valuesWait ? inValues(d.attributes) : attributes } : { attributes, box_caption, body_md }), ...(datesWait ? {} : { dates_meta, dates_unread }) } : d));
        }
        known.current.set(at(job), saved.entry);
        savedRef.current(saved.entry);
        if (mounted.current) setSaves((n) => n + 1);
      } catch (err) {
        if (job === dropped.current || (job.of !== undefined && gone.current.has(at(job)))) return;
        if (!transient(err)) {
          if (job.of !== undefined) {
            failed.current.set(at(job), { job: { ...job, patch: { ...failed.current.get(at(job))?.job.patch, ...job.patch } }, message: errorMessage(err) });
            tellAway(pageOf(job));
          } else {
            const parts = Object.entries(job.patch) as [string, string][];
            // Which part was it? Each is tried by itself.
            if (parts.length > 1) for (const [k, v] of parts) enqueue({ ...job, patch: { [k]: v }, alone: k }, true);
            else {
              const [[k, v]] = parts;
              const since = queue.current.find((j) => sameTarget(j, job) && k in j.patch)?.patch as Record<string, string> | undefined;
              keptOf(at(job)).set(k, { value: since?.[k] ?? v, message: errorMessage(err) });
              tellAway(at(job));
            }
          }
          return;
        }
        const newer = queue.current.some((j) => sameSave(j, job));
        enqueue(job, true);
        retry = !newer; // with newer edits waiting, the merged save goes now
      }
    })();
    await inFlight.current;
    inFlight.current = null;
    sending.current = null;
    if (retry) {
      if (mounted.current) {
        setStatus("error");
        timer.current = setTimeout(() => void flush(), RETRY_DELAY);
      }
      return;
    }
    if (queue.current.length) return flush();
    if (mounted.current) setStatus("saved");
  };
  /** Saves everything typed, the name included. */
  const saveAll = () => {
    const job = typedName.current;
    typedName.current = null;
    if (job?.patch.name?.trim()) send(job);
    else if (job && mounted.current) {
      setDraft((d) => (d && d.id === job.id ? { ...d, name: known.current.get(at(job))?.name ?? "" } : d));
      setProblems([{ key: "name", message: T.entry.needsName }]);
    }
    return flush();
  };
  const flushRef = useRef(saveAll);
  flushRef.current = saveAll;

  const key = entry ? `${timeline}|${entry.id}` : "";
  useEffect(() => {
    setDraft(entry ? { ...entry, ...typedOn(key) } : null);
    setEditing(false);
    setProblems([]);
    setSaveError(null);
    setStatus("idle");
    if (entry) known.current.set(key, entry);
    shown.current = entry ? { timeline, id: entry.id, patch: {} } : null;
    if (!entry) return;
    // Leaving the page (another entry, another timeline) saves what is waiting, and tries once more what was refused.
    return () => {
      for (const [k, v] of Object.entries(keptParts(key))) enqueue({ timeline, id: entry.id, patch: { [k]: v }, alone: k }, true);
      for (const { job } of failedOf(key)) enqueue(job, true);
      void flushRef.current();
    };
  }, [key]);
  useEffect(() => {
    setLoads((n) => n + 1);
    const waiting = typedName.current || (draft && queue.current.some((j) => j.id === draft.id && j.timeline === timeline));
    // A relationship on its way says nothing about the entry's text.
    if (entry && draft && entry.id === draft.id && !waiting && (!inFlight.current || sending.current?.of !== undefined)) {
      // Keep the draft in step with fresh loads (archive, restore) when nothing is waiting to be saved.
      setDraft({ ...entry, ...keptParts(key) });
      known.current.set(key, entry);
    }
  }, [entry]);
  // The type is fetched again when editing starts, so fields changed in the type editor meanwhile show.
  useEffect(() => {
    if (!entry) return;
    let live = true;
    getType(entry.type_id)
      .then((t) => {
        if (!live || !t) return;
        setType(t);
        setTargets({});
        const links = [...t.inherited.map((i) => i.field), ...t.fields].filter((f) => f.kind === "reference" || f.kind === "reference_list");
        for (const f of links) {
          listLinkTargets(timeline, f.target_type)
            .then((list) => live && list && setTargets((x) => ({ ...x, [f.key]: list })))
            .catch(() => {});
        }
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [entry?.type_id, timeline, editing]);
  useEffect(() => {
    listCanonStatuses().then((s) => s && setStatuses(s)).catch(() => {});
  }, []);
  useEffect(() => {
    mounted.current = true;
    return () => {
      // Send what is waiting once more, but never retry from a page that is gone.
      mounted.current = false;
      clearTimeout(timer.current);
      void flushRef.current();
    };
  }, []);

  const change = (patch: EntryPatch, view: Partial<Entry>) => {
    if (!draft) return;
    setDraft((d) => (d ? { ...d, ...view } : d));
    send({ timeline, id: draft.id, patch });
    later();
  };
  const later = () => {
    setStatus("saving");
    clearTimeout(timer.current);
    timer.current = setTimeout(() => void flush(), SAVE_DELAY);
  };
  /** A change to one of the page's relationships, saved as the entry's own are. */
  const changeRelationship = (id: string, patch: RelationshipPatch) => {
    if (!draft) return;
    gone.current.delete(`${timeline}|${id}`);
    // From and To may be asked for one after the other before the first is saved.
    const anew = patch.anew && { anew: [...new Set([...(typed(id).anew ?? []), ...patch.anew])] };
    enqueue({ timeline, id, of: draft.id, patch: { ...failed.current.get(at({ timeline, id }))?.job.patch, ...patch, ...anew } });
    later();
  };
  /** What of a relationship is typed and not yet saved: it stands over what the core last said. */
  const typed = (id: string): RelationshipPatch => {
    const part = (job: Job | null | undefined) => (job?.of !== undefined && job.id === id && job.timeline === timeline ? job.patch : {});
    return { ...failed.current.get(at({ timeline, id }))?.job.patch, ...part(sending.current), ...part(queue.current.find((j) => j.id === id && j.timeline === timeline)) };
  };
  /** A relationship that is gone from this timeline has nothing left to save. */
  const forget = (id: string) => {
    gone.current.add(`${timeline}|${id}`);
    const others = queue.current.filter((j) => j.id !== id || j.timeline !== timeline);
    const waited = others.length < queue.current.length;
    queue.current = others;
    if (!failed.current.delete(at({ timeline, id })) && !waited) return;
    setForgot((n) => n + 1);
    if (others.length || inFlight.current) return;
    clearTimeout(timer.current);
    setStatus("saved");
  };
  /** What was typed on these pages is not wanted any more; `ties`: nor what was changed of their relationships. */
  const drop = (gone: (page: string) => boolean, ties: boolean) => {
    const ours = (j: Job) => gone(pageOf(j)) && (ties || j.of === undefined);
    if (typedName.current && ours(typedName.current)) typedName.current = null;
    if (sending.current && ours(sending.current)) dropped.current = sending.current;
    queue.current = queue.current.filter((j) => !ours(j));
    for (const page of [...kept.current.keys()]) if (gone(page)) kept.current.delete(page);
    for (const [k, { job }] of [...failed.current]) if (ours(job)) failed.current.delete(k);
  };
  /** A deleted entry has nothing left to save, in any timeline. */
  const forgetEntry = (id: string) => drop((page) => page.endsWith(`|${id}`), true);
  /** An older version was restored, which is the newer decision; it leaves the relationships as they are. */
  const forgetText = () => drop((page) => page === key, false);
  /** The fields of these types got other keys or went: values that wait must not bring the old ones back. */
  const retype = (types: string[], before: FieldDef[], after: FieldDef[]) => {
    const keys = new Map(before.map((f) => [f.key, after.find((x) => x.id === f.id)?.key]));
    const moved = (json: string) => JSON.stringify(Object.fromEntries(Object.entries(parse(json)).flatMap(([k, v]) => (keys.has(k) ? (keys.get(k) ? [[keys.get(k)!, v]] : []) : [[k, v]]))));
    const ours = (page: string) => types.includes(known.current.get(page)?.type_id ?? "");
    for (const j of queue.current) if (j.of === undefined && j.patch.attributes && ours(at(j))) j.patch.attributes = moved(j.patch.attributes);
    for (const [page, parts] of kept.current) {
      const part = parts.get("attributes");
      if (part && ours(page)) part.value = moved(part.value);
    }
  };
  const setName = (name: string) => {
    if (!draft) return;
    setDraft((d) => (d ? { ...d, name } : d));
    typedName.current = { timeline, id: draft.id, patch: { name } };
    setProblems((p) => p.filter((x) => x.key !== "name"));
    setStatus("idle");
  };
  const setField = (k: string, v: unknown) => {
    if (!draft) return;
    const attrs = parse(draft.attributes);
    if (v === undefined) delete attrs[k];
    else attrs[k] = v;
    const text = JSON.stringify(attrs);
    change({ attributes: text }, { attributes: text });
  };
  const setDates = (d: Dates) => {
    const text = JSON.stringify(d);
    change({ dates_meta: text }, { dates_meta: text });
  };
  const done = () => {
    void saveAll();
    setEditing(false);
  };
  /** Shows a change saved some other way (aliases, tags) without queueing a save. */
  const adopt = (next: Partial<Entry>) => setDraft((d) => (d ? { ...d, ...next } : d));
  const fields: FieldDef[] = type ? [...type.inherited.map((i) => i.field), ...type.fields] : [];
  /** The entry a link leads to, with its name as it is now. */
  const linked = (id: string): Linked | undefined => linkedIn(draft, id) ?? Object.values(targets).flat().find((t) => t.id === id);
  const waits = () => queue.current.length > 0 || !!inFlight.current || !!typedName.current;
  /** Whether a change still waits to be saved, or couldn't be on the open page. */
  const unsaved = () => waits() || keptOf(key).size > 0 || failedOf(key).length > 0;
  /** The names of all entries with something unsaved, also of pages left meanwhile. */
  const unsavedIn = () => {
    const jobs = [...queue.current, sending.current, typedName.current, ...[...failed.current.values()].map(({ job }) => job)];
    const pages = [...jobs.filter((j) => !!j).map((j) => pageOf(j!)), ...[...kept.current].filter(([, parts]) => parts.size).map(([page]) => page)];
    return [...new Set(pages)].map((page) => known.current.get(page)?.name ?? "");
  };
  return { timeline, draft, unsaved, unsavedIn, waiting: waits, adopt, editing, setEditing: setEditing as (on: boolean) => void, done, flush: saveAll, setName, status, saveError: saveError ?? keptOf(key).values().next().value?.message ?? failedOf(key)[0]?.message ?? null, setSaveError, problems, fields, targets, linked, statuses, change, setField, setDates, setProblems, saves, loads, stored: known.current.get(key), changeRelationship, typed, forget, forgetEntry, forgetText, retype, refusal: (id: string) => failed.current.get(at({ timeline, id }))?.message };
}
export type Editor = ReturnType<typeof useEntryEditor>;

/** For the title's size: a long name is set smaller (theme.css). */
const lengthOf = (name: string) => ({ "--long": Math.max(name.length, 1) }) as CSSProperties;

const STATUS_TEXT: Record<Status, string> = { idle: "", saving: T.entry.saving, saved: T.entry.saved, error: T.entry.retrying };

/** Entries whose text is edited as Markdown, remembered until the app closes. */
const inMarkdown = new Set<string>();

export function EntryArticle({
  ed,
  timelineName,
  isCanon,
  onArchive,
  onRestore,
  onDelete,
  onHistory,
  onTies,
  timeline,
  onOpen,
  pictures,
  crumbs,
  views,
  facts,
  box,
  contents,
  children,
}: {
  /** What stands under the article. */
  children?: ReactNode;
  pictures: Pictures;
  /** The way up from this page, over the name. */
  crumbs?: ReactNode;
  /** The choice between the views, beside the type. */
  views?: ReactNode;
  /** Shown in place of the text. */
  facts?: ReactNode;
  /** Shown over the text. */
  box?: ReactNode;
  contents?: RefObject<ContentsActions | null>;
  ed: Editor;
  timeline: string;
  onOpen: (e: { id: string; name: string }) => void;
  timelineName: string;
  isCanon: boolean;
  onArchive: () => void;
  onRestore: () => void;
  onDelete: () => void;
  onHistory: () => void;
  onTies: () => void;
}) {
  const e = ed.draft;
  const nameRef = useRef<HTMLInputElement>(null);
  const [source, setSource] = useState(false);
  useEffect(() => setSource(!!e && inMarkdown.has(e.id)), [e?.id]);
  useEffect(() => {
    // A new entry opens with its placeholder name selected, ready to type over.
    if (ed.editing && e?.name === T.common.untitled) nameRef.current?.select();
  }, [ed.editing]);
  const text = useRef<HTMLDivElement>(null);
  const { button, list } = useContents(text, `${timeline}|${e?.id}`, contents);
  if (!e) return null;
  const nameProblem = ed.problems.find((p) => p.key === "name");
  const kind = (
    <p className="subtitle">
      {e.type_name} · <span className="tag">{e.canon_label}</span>
    </p>
  );
  return (
    <article>
      {e.archived && (
        <div className="banner notice">
          {T.entry.archived}
          <span className="spacer" />
          <button type="button" className="ghost" onClick={onRestore}>
            <RotateCcw size={14} aria-hidden="true" /> {T.common.restore}
          </button>
          <button type="button" className="ghost danger" onClick={onDelete}>
            <Trash2 size={14} aria-hidden="true" /> {T.entry.deleteForGood}
          </button>
        </div>
      )}
      {e.then && e.then.presence !== "there" && (
        <div className="banner notice">
          {e.then.presence === "not_yet" ? T.asOf.notYet(e.then.words) : e.then.presence === "over" ? T.asOf.over(e.then.words) : T.asOf.unsure}
        </div>
      )}
      {ed.editing && !isCanon && <div className="banner notice">{T.entry.onlyHere(timelineName)}</div>}
      <div className="entry-head">
        {crumbs}
        <div className="title-row">
          {ed.editing ? (
            <input
              ref={nameRef}
              className="title edit"
              {...flagged("name", nameProblem)}
              style={lengthOf(e.name)}
              aria-label={T.common.name}
              onBlur={() => void ed.flush()}
              autoFocus
              value={e.name}
              onChange={(x) => ed.setName(x.target.value)}
            />
          ) : (
            <div className="title-block">
              <h1 className="title" style={lengthOf(named(e.name))}>{named(e.name)}</h1>
            </div>
          )}
          <span className="save-status" aria-live="polite">
            {ed.saveError ? T.entry.notSaved(ed.saveError) : STATUS_TEXT[ed.status]}
          </span>
          {ed.editing ? (
            <button type="button" className="primary" onClick={ed.done}>
              <Check size={14} aria-hidden="true" /> {T.common.done}
            </button>
          ) : (
            <span className="title-actions">
              {!e.archived && (
                <button type="button" className="ghost" onClick={() => ed.setEditing(true)}>
                  <Pencil size={14} aria-hidden="true" /> {leaving(T.entry.edit)}
                </button>
              )}
              <button type="button" className="ghost" title={T.entry.historyHow} onClick={onHistory}>
                <FileClock size={14} aria-hidden="true" /> {leaving(T.common.history)}
              </button>
              <button type="button" className="ghost" title={T.ties.show} onClick={onTies}>
                <Network size={14} aria-hidden="true" /> {T.ties.chart}
              </button>
              {!e.archived && (
                <button type="button" className="ghost" title={T.entry.archiveHow} onClick={onArchive}>
                  <Archive size={14} aria-hidden="true" /> {T.common.archive}
                </button>
              )}
            </span>
          )}
        </div>
        {nameProblem && <p id="name-problem" className="field-problem">{nameProblem.message}</p>}
        <div className="view-row">
          {kind}
          <span className="view-tools">
            {button}
            {views}
          </span>
        </div>
        {ed.editing ? (
            <textarea
              className="lede edit"
              aria-label={T.common.summary}
              onBlur={() => void ed.flush()}
              rows={2}
              placeholder={T.entry.summaryHow}
              value={e.summary}
              onChange={(x) => ed.change({ summary: x.target.value }, { summary: x.target.value })}
            />
        ) : (
          e.summary && <p className="lede">{e.summary}</p>
        )}
      </div>
      {box}
      <div className={`entry-cols${list ? " with-contents" : ""}`}>
      {list}
      <div ref={text} className="entry-text">
      {e.then && !facts && e.body_md.trim() && <p className="one-text">{T.asOf.article}</p>}
      {facts ?? (ed.editing || e.body_md.trim() ? (
        <BodyEditor
          key={`${timeline}|${e.id}`}
          value={e.body_md}
          editing={ed.editing}
          source={source}
          onSource={(on) => {
            if (on) inMarkdown.add(e.id);
            else inMarkdown.delete(e.id);
            setSource(on);
          }}
          timeline={timeline}
          links={e.links}
          onChange={(md) => ed.change({ body_md: md }, { body_md: md })}
          onBlur={() => void ed.flush()}
          onOpen={onOpen}
          onProblem={ed.setSaveError}
          pictures={pictures}
        />
      ) : (
        !e.summary && <p className="muted">{T.entry.empty}</p>
      ))}
      {!facts && <Sources ed={ed} />}
      {children}
      {!facts && <Notes ed={ed} />}
      </div>
      </div>
    </article>
  );
}

function Chips({ words, items, onChange, editing }: { words: typeof T.entry.alias; items: string[]; onChange: (v: string[]) => void; editing: boolean }) {
  const [text, setText] = useState("");
  const adding = useRef<HTMLInputElement>(null);
  if (!editing && items.length === 0) return null;
  return (
    <div className="chips">
      {items.map((a) => (
        <span key={a} className="chip">
          {a}
          {editing && (
            <button type="button" className="chip-remove" aria-label={words.remove(a)} onClick={() => (onChange(items.filter((x) => x !== a)), adding.current?.focus())}>
              <X size={11} aria-hidden="true" />
            </button>
          )}
        </span>
      ))}
      {editing && (
        <input
          ref={adding}
          aria-label={words.add}
          placeholder={words.ask}
          value={text}
          onChange={(x) => setText(x.target.value)}
          onKeyDown={(x) => {
            if (x.key !== "Enter" || !text.trim()) return;
            x.preventDefault();
            if (!items.includes(text.trim())) onChange([...items, text.trim()]);
            setText("");
          }}
        />
      )}
    </div>
  );
}

/** Marks a box whose value has a problem, and ties the message (`<id>-problem`) to it. */
const flagged = (id: string, bad: unknown) => (bad ? { "aria-invalid": true, "aria-describedby": `${id}-problem` } : {});

/** One end of a date: the entry's own, or of the field `name`, which it names for a screen reader. */
function DateInput({ id, label, name, end, dates, onChange, required, ...rest }: { id: string; label: string; name?: string; end: "from" | "to"; dates: Dates; onChange: (d: Dates) => void; required?: boolean; of: DatesOf; field?: string; problem?: string }) {
  const other = end === "from" ? "to" : "from";
  return (
    <div>
      <dt>
        <label htmlFor={id}>
          {name && <span className="sr-only">{name} </span>}
          {label}
        </label>
      </dt>
      <dd>
        <DateBox
          {...rest}
          end={end}
          input={{ id, "aria-required": required || undefined }}
          value={String(dates[end]?.entered ?? "")}
          onChange={(text) => {
            const next = { ...dates };
            if (text.trim() === "") delete next[end];
            else next[end] = { entered: text.trim() };
            onChange(next);
          }}
          onAnew={() => onChange({ ...dates, [end]: { ...dates[end], anew: true } })}
          onBoth={dates[other]?.entered ? undefined : (from, to) => onChange({ from: { entered: from }, to: { entered: to } })}
        />
      </dd>
    </div>
  );
}

/** A date field's ends. Anything else stored there (older versions kept plain text) counts as the start, as typed. */
function datesOf(value: unknown): Dates {
  if (value && typeof value === "object" && !Array.isArray(value)) return value;
  const entered = value == null ? "" : show(value).trim();
  return entered ? { from: { entered } } : {};
}

/** Whether an end wasn't understood when it was saved. Its box says so, and nothing else has to. Asked of what is stored, where the hints come from. */
export const hasUnread = (value: unknown) => Object.values(datesOf(value)).some((end) => !!end?.calendar && end.lo === undefined);

export function FieldInput({ f, value, ed, bad, of, prefix = "field" }: { f: FieldDef; value: unknown; ed: Pick<Editor, "setField" | "targets"> & Partial<Pick<Editor, "linked">>; bad: boolean; of: DatesOf; prefix?: string }) {
  const id = `${prefix}-${f.key}`;
  const box = { id, "aria-required": f.required || undefined, ...flagged(id, bad) };
  const set = (v: unknown) => ed.setField(f.key, v);
  /** What is chosen and can't be chosen any more: it is archived, or gone. */
  const told = (t: string) => {
    const to = ed.linked?.(t);
    return !to ? T.entry.goneLink : to.archived ? T.entry.archivedNamed(named(to.name)) : named(to.name);
  };
  switch (f.kind) {
    case "number":
      return (
        <input
          {...box}
          type="number"
          value={typeof value === "number" ? value : ""}
          onChange={(x) => set(x.target.value === "" ? undefined : Number(x.target.value))}
        />
      );
    case "date": {
      const dates = datesOf(value);
      const end = {
        name: f.label,
        of,
        field: f.key,
        dates,
        onChange: (d: Dates) => set(d.from || d.to ? d : undefined),
        problem: bad ? `${id}-problem` : undefined,
      };
      // One end is enough for a required date.
      return (
        <div role="group" aria-labelledby={`${id}-label`}>
          <dl>
            <DateInput {...end} id={`${id}-from`} label={T.common.from} end="from" required={f.required && !dates.to} />
            <DateInput {...end} id={`${id}-to`} label={T.common.to} end="to" required={f.required && !dates.from} />
          </dl>
        </div>
      );
    }
    case "boolean":
      return <input {...box} type="checkbox" checked={value === true} onChange={(x) => set(x.target.checked)} />;
    case "rich_text":
      return <textarea {...box} rows={3} value={typeof value === "string" ? value : ""} onChange={(x) => set(x.target.value || undefined)} />;
    case "enum":
      return (
        <select {...box} value={typeof value === "string" ? value : ""} onChange={(x) => set(x.target.value || undefined)}>
          <option value="">{T.common.none}</option>
          {f.options.map((o) => (
            <option key={o.key} value={o.key}>
              {o.label}
            </option>
          ))}
        </select>
      );
    case "reference":
      return (
        <select {...box} value={typeof value === "string" ? value : ""} onChange={(x) => set(x.target.value || undefined)}>
          <option value="">{T.common.none}</option>
          {typeof value === "string" && value && !ed.targets[f.key]?.some((t) => t.id === value) && <option value={value}>{told(value)}</option>}
          {(ed.targets[f.key] ?? []).map((t) => (
            <option key={t.id} value={t.id}>
              {named(t.name)}
            </option>
          ))}
        </select>
      );
    case "reference_list": {
      const ids = Array.isArray(value) ? (value as string[]) : [];
      const names = new Map((ed.targets[f.key] ?? []).map((t) => [t.id, named(t.name)]));
      return (
        <div className="chips">
          {ids.map((t) => (
            <span key={t} className="chip">
              {names.get(t) ?? told(t)}
              <button type="button" className="chip-remove" aria-label={T.entry.remove(names.get(t) ?? told(t))} onClick={() => (set(ids.filter((x) => x !== t)), document.getElementById(id)?.focus())}>
                <X size={11} aria-hidden="true" />
              </button>
            </span>
          ))}
          <select {...box} value="" onChange={(x) => x.target.value && set([...ids, x.target.value])}>
            <option value="">{T.entry.add}</option>
            {(ed.targets[f.key] ?? []).filter((t) => !ids.includes(t.id)).map((t) => (
              <option key={t.id} value={t.id}>
                {named(t.name)}
              </option>
            ))}
          </select>
        </div>
      );
    }
    default:
      return <input {...box} value={typeof value === "string" ? value : value == null ? "" : show(value)} onChange={(x) => set(x.target.value || undefined)} />;
  }
}

/** A linked entry by its name, with its own picture if it has one. Without `onOpen` only to look at. */
export function LinkedEntry({ to, onOpen, mark, children }: { to: Linked; onOpen?: OnOpen; /** What more its right-click menu needs to know. */ mark?: object; children?: ReactNode }) {
  const owner = `entry:${to.id}`;
  const inside = (
    <>
      {usePicture(owner) && (
        <span className="seal tiny">
          <Terrain owner={owner} seed={to.id} round />
        </span>
      )}
      <span>
        {named(to.name)}
        {to.archived && (
          <>
            {" "}
            <small>{T.entry.archivedLink}</small>
          </>
        )}
        {children}
      </span>
    </>
  );
  const look = `linked${to.archived ? " old" : ""}`;
  return onOpen ? (
    <button type="button" className={`link ${look}`} data-picture={owner} data-name={to.name} data-archived={to.archived ? "" : undefined} {...mark} onClick={() => onOpen(to)}>
      {inside}
    </button>
  ) : (
    <span className={look}>{inside}</span>
  );
}

type OnOpen = (e: { id: string; name: string }) => void;
/** A field's value for reading. `links`: what several lines of text can lead to. */
export function FieldValue({ f, value, ed, links, onOpen }: { f: FieldDef | undefined; value: unknown; ed: Pick<Editor, "timeline" | "linked">; links: LinkTarget[]; onOpen?: OnOpen }) {
  const link = (id: string) => {
    const to = ed.linked(id);
    return to ? <LinkedEntry key={id} to={to} onOpen={onOpen} /> : <span key={id} className="linked gone">{T.entry.goneLink}</span>;
  };
  if (f?.kind === "reference" && typeof value === "string") return link(value);
  if (f?.kind === "reference_list" && Array.isArray(value)) return <>{(value as string[]).map(link)}</>;
  if (f?.kind === "boolean") return <>{value ? T.common.yes : T.common.no}</>;
  if (f?.kind === "enum") return <>{f.options.find((o) => o.key === value)?.label ?? show(value)}</>;
  if (f?.kind === "rich_text" && typeof value === "string") return <SmallText {...onlyRead} value={value} timeline={ed.timeline} links={links} onOpen={onOpen} />;
  return <>{show(value)}</>;
}
const nothing = () => {};
const onlyRead = { editing: false, attrs: {}, onChange: nothing, onBlur: nothing, onProblem: nothing };

/** What a calculated field comes to, or what it still waits for, and the button that explains it. */
function CalculatedValue({ c, label, ed, onEditType }: { c: Calculated | undefined; label: string; ed: Editor; onEditType: EditType }) {
  const [from, setFrom] = useState<HTMLElement | null>(null);
  return (
    <span className="calc-value">
      {c?.shown ? <span>{c.shown}</span> : <span className="calc-missing">{c?.needs.length ? T.entry.needs(c.needs) : c?.how}</span>}
      {c && (
        <button type="button" className="ghost icon" data-how={c.key} aria-label={T.calc.howIs(label)} title={T.calc.how} aria-haspopup="dialog" aria-expanded={!!from} onMouseDown={(e) => e.preventDefault()} onClick={(e) => setFrom(from ? null : e.currentTarget)}>
          <CalculatorIcon size={15} aria-hidden="true" />
        </button>
      )}
      {from && c && <Why c={c} label={label} from={from} timeline={ed.timeline} id={ed.draft!.id} onClose={() => setFrom(null)} onEditType={onEditType} />}
    </span>
  );
}

/** What a right-click on a date in the fact box is told: the ids of its boxes. */
const dateRow = (label: string, boxes: string[]) => ({ "data-picture": MOMENT + boxes.join(" "), "data-name": label, "data-bare": true });
/** What a right-click on a result is told about it. */
export const RESULT = "result:";
const ofResult = (f: FieldDef | undefined) => (f?.kind === "calculated" ? { "data-picture": RESULT + f.key, "data-name": f.label, "data-bare": true } : {});

/** Opens a type's editor at one of its fields. */
export type EditType = (typeId: string, name: string, field: string) => void;

/** How a result came about, beside its button. */
function Why({ c, label, from, timeline, id, onClose, onEditType }: { c: Calculated; label: string; from: HTMLElement; timeline: string; id: string; onClose: () => void; onEditType: EditType }) {
  const [why, setWhy] = useState<Explained | null>(null);
  const [error, setError] = useState("");
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => box.current!.focus(), []);
  useEffect(() => {
    let live = true;
    explainCalculation(timeline, id, c.key)
      .then((why) => live && (setWhy(why), setError("")))
      .catch((err) => live && (setWhy(null), setError(errorMessage(err))));
    return () => {
      live = false;
    };
  }, [c, timeline, id]);
  useLayoutEffect(() => {
    const at = from.getBoundingClientRect();
    const { offsetWidth: w, offsetHeight: h, style } = box.current!;
    style.left = `${Math.max(8, Math.min(at.right - w, window.innerWidth - w - 8))}px`;
    style.top = `${Math.max(8, at.bottom + 6 + h > window.innerHeight - 8 ? at.top - h - 6 : at.bottom + 6)}px`;
  }, [why, error]);
  const [start, end] = why?.inputs ?? [];
  return createPortal(
    <div
      ref={box}
      role="dialog"
      aria-label={T.calc.howIs(label)}
      aria-describedby="calc-why"
      tabIndex={-1}
      className="popup why"
      onKeyDown={(e) => {
        keepFocus(e);
        if (e.key === "Escape") (from.focus(), onClose());
      }}
      onBlur={(e) => !e.currentTarget.contains(e.relatedTarget) && document.hasFocus() && onClose()}
    >
      <div id="calc-why" aria-live="polite">
        {error && <p className="error">{error}</p>}
        {!!why?.reads.length && (
          <p className="reads-as">
            <Reads reads={why.reads} />
          </p>
        )}
        {why?.span && start.shown && end.shown && c.shown ? (
          <ul className="span">
            <li>{start.shown}</li>
            <li className="n">{c.shown}</li>
            <li>{end.shown}</li>
          </ul>
        ) : (
          !!why?.inputs.length && (
            <dl className="inputs">
              {why.inputs.map((i) => (
                <div key={i.label}>
                  <dt>{i.label}</dt>
                  <dd>{i.shown || <span className="calc-missing">{T.calc.notFilledIn}</span>}</dd>
                </div>
              ))}
            </dl>
          )
        )}
        {(why?.note || c.how) && <p>{why?.note || c.how}</p>}
      </div>
      {why && (
        <button type="button" className="ghost" onClick={() => (onClose(), onEditType(why.type_id, why.type_name, why.field_id))}>
          <Pencil size={14} aria-hidden="true" /> {T.calc.change(why.type_name)}
        </button>
      )}
    </div>,
    document.body,
  );
}

/** Goes to a part of the page, with the focus. */
export const jumpTo = (id: string) => {
  const part = document.getElementById(id);
  part?.scrollIntoView?.({ block: "start" });
  part?.focus({ preventScroll: true });
};

/** An entry's dates and fields under their headings, to read or to fill in. */
function factsOf(ed: Editor, e: Entry, onOpen: OnOpen, onEditType: EditType, ties: Tied, { lines, error, add }: Lines): Group[] {
  const attrs = parse(e.attributes);
  const dates = parse(e.dates_meta) as Dates;
  const problem = (k: string) => ed.problems.find((p) => p.key === k)?.message;
  const results = new Map(e.calculated.map((c) => [c.key, c]));
  // Read, a page shows what is there: a result, or why there can't be one.
  const isThere = (f: FieldDef) =>
    f.kind === "calculated" ? !!(results.get(f.key)?.shown || results.get(f.key)?.how) : f.kind === "relationships" ? !!error || taken(f.from, lines ?? [], ties.kinds).length > 0 : attrs[f.key] != null;
  const people = {
    kinds: ties.kinds,
    canon: ties.canon,
    onOpen,
    editing: ed.editing && !e.archived,
    note: (r: Related) => [r.claimed_by && T.relationships.claimedBy(named(r.claimed_by.name)), r.canon_status !== e.canon_status && (ed.statuses.find((s) => s.key === r.canon_status)?.label ?? r.canon_status)].filter(Boolean) as string[],
  };
  const tied = (f: FieldDef) => (error ? <span className="field-problem">{error}</span> : <RelationshipRow f={f} lines={lines ?? []} how={people} ed={ed} ties={ties} add={add} />);
  const calculated = (f: FieldDef) => <CalculatedValue c={results.get(f.key)} label={f.label} ed={ed} onEditType={onEditType} />;
  const wide = (f: FieldDef | undefined) => (f?.kind === "rich_text" ? "wide" : undefined);
  const read = (k: string, label: string, f?: FieldDef) => (
    <div key={k} className={wide(f)} {...ofResult(f)} {...(f?.kind === "date" && dateRow(f.label, [`field-${f.key}-from`, `field-${f.key}-to`]))}>
      <dt>{label}</dt>
      <dd>
        {f?.kind === "calculated" ? calculated(f) : f?.kind === "relationships" ? tied(f) : <FieldValue f={f} value={attrs[k]} ed={ed} links={e.links} onOpen={onOpen} />}
        {problem(k) && <span className="field-problem">{problem(k)}</span>}
      </dd>
    </div>
  );
  const here: DatesOf = { timeline: ed.timeline, id: e.id, relationship: false, loads: ed.loads + ed.saves };
  const write = (f: FieldDef) => {
    const id = `field-${f.key}`;
    const bad = f.kind === "date" && hasUnread(parse(ed.stored?.attributes ?? "{}")[f.key]) ? undefined : problem(f.key);
    const value = attrs[f.key];
    return (
      <div key={f.key} className={wide(f)} {...ofResult(f)}>
        <dt>
          {/* A date has two boxes, each with a label of its own, and several lines are no box a label can point at. A calculated field has none. */}
          {f.kind === "calculated" || f.kind === "relationships" ? (
            f.label
          ) : (
            <label id={`${id}-label`} htmlFor={f.kind === "date" || f.kind === "rich_text" ? undefined : id}>
              {f.label}
              {f.required && <span aria-hidden="true"> *</span>}
            </label>
          )}
        </dt>
        <dd>
          {f.kind === "calculated" ? (
            calculated(f)
          ) : f.kind === "relationships" ? (
            tied(f)
          ) : f.kind === "rich_text" ? (
            <SmallText
              attrs={{ id, "aria-labelledby": `${id}-label`, "aria-multiline": "true", ...(f.required && { "aria-required": "true" }), ...(bad && { "aria-invalid": "true", "aria-describedby": `${id}-problem` }) }}
              value={typeof value === "string" ? value : ""}
              editing
              timeline={ed.timeline}
              links={e.links}
              onChange={(text) => ed.setField(f.key, text || undefined)}
              onBlur={() => void ed.flush()}
              onOpen={onOpen}
              onProblem={ed.setSaveError}
            />
          ) : (
            <FieldInput f={f} value={value} ed={ed} bad={!!bad} of={here} />
          )}
          {bad && <span id={`${id}-problem`} className="field-problem">{bad}</span>}
        </dd>
      </div>
    );
  };
  // What the core couldn't read is said at its box.
  const wrong = ed.editing && !e.dates_unread.length ? problem("dates") : undefined;
  const end = (at: "from" | "to") => {
    if (ed.editing) return <DateInput key={at} id={`date-${at}`} label={T.common[at]} end={at} dates={dates} of={here} problem={wrong && "date-problem"} onChange={ed.setDates} />;
    return dates[at]?.entered && (
      <div key={at} {...dateRow(T.common[at], [`date-${at}`])}>
        <dt>{T.common[at]}</dt>
        <dd>{dates[at].entered}</dd>
      </div>
    );
  };
  const groups: Group[] = grouped(ed.fields.filter((f) => f.kind !== "sides" && (ed.editing || isThere(f)))).map((g) => ({ name: g.name, problem: g.fields.some((f) => problem(f.key)), rows: g.fields.map((f) => (ed.editing ? write(f) : read(f.key, f.label, f))) }));
  // What is kept under a key the type no longer has stands with what has no heading.
  const known = new Set(ed.fields.map((f) => f.key));
  const extra = ed.editing ? [] : Object.keys(attrs).filter((k) => !known.has(k)).map((k) => read(k, k));
  if (extra.length && groups[0]?.name !== "") groups.unshift({ name: "", rows: [] });
  if (extra.length) groups[0].rows.push(...extra);
  const first = [end("from"), end("to"), wrong && <p key="dates" id="date-problem" className="field-problem">{wrong}</p>].filter(Boolean);
  if (first.length && !groups.length) groups.push({ name: "", rows: [] });
  if (first.length) groups[0].rows.unshift(...first);
  for (const f of ed.fields.filter((f) => f.kind === "sides")) {
    if (!ed.editing && !error && !hasSides(f, attrs[f.key], lines ?? [], ties.kinds)) continue;
    const block = (
      <>
        {/* Until they are known nobody is said to stand nowhere. */}
        {(lines || error) && <Sides f={f} value={attrs[f.key]} lines={lines ?? []} how={people} ed={ed} ties={ties} add={add} />}
        {error && <p role="alert" className="field-problem">{error}</p>}
        {problem(f.key) && <p className="field-problem">{problem(f.key)}</p>}
      </>
    );
    groups.push({ name: f.label, rows: [], block });
  }
  return groups;
}

/** The fact box of the entry that is open: in the panel with its `head`, or at the page's width (`all`: unfolded). */
export function EntryBox({ ed, list, files, onOpen, onEditType, ties, ...how }: { ed: Editor; list: Attachment[]; files: RefObject<FileActions | null>; onOpen: OnOpen; onEditType: EditType; ties: Tied; head?: boolean; all?: boolean; none?: ReactNode }) {
  const e = ed.draft;
  const lines = useLines(ed.fields, ed.timeline, e?.id, ties.revision, ed.saves);
  if (!e) return null;
  return (
    <FactBox
      key={`${ed.timeline}|${e.id}`}
      entry={e}
      list={list}
      files={files}
      groups={factsOf(ed, e, onOpen, onEditType, ties, lines)}
      editing={ed.editing}
      caption={(instead, pictures) =>
        ed.editing && (pictures || e.box_caption) ? (
          <SmallText
            attrs={{ "aria-label": T.views.boxCaption }}
            line
            hint={instead || T.views.boxCaptionHow}
            value={e.box_caption}
            editing
            timeline={ed.timeline}
            links={e.links}
            onChange={(text) => ed.change({ box_caption: text }, { box_caption: text })}
            onBlur={() => void ed.flush()}
            onOpen={onOpen}
            onProblem={ed.setSaveError}
          />
        ) : e.box_caption ? (
          <SmallText {...onlyRead} value={e.box_caption} timeline={ed.timeline} links={e.links} onOpen={onOpen} />
        ) : (
          instead
        )
      }
      {...how}
    />
  );
}

/** The panel beside the page. `box`: where the fact box goes; without it that stands elsewhere, and the status is said here. */
export function EntryDetails({ ed, kept, onOpen, onShared, box, onJump }: { ed: Editor; kept: Attachment[]; onOpen: OnOpen; onShared: () => void; box?: ReactNode; onJump: (id: string) => void }) {
  const e = ed.draft;
  if (!e) return null;
  const problem = (k: string) => ed.problems.find((p) => p.key === k)?.message;
  const shared = (save: Promise<void>, next: Partial<Entry>) =>
    save
      .then(() => {
        ed.adopt(next);
        onShared();
      }).catch((err) => ed.setProblems([{ key: "", message: errorMessage(err) }]));

  return (
    <>
      {box || <h2 className="side-heading">{e.type_name}</h2>}
      {ed.editing ? (
        <dl className="infobox editing">
          <div>
            <dt>
              <label htmlFor="canon-status">{T.common.canonStatus}</label>
            </dt>
            <dd>
              <select
                id="canon-status"
                value={e.canon_status}
                onChange={(x) => {
                  const label = ed.statuses.find((s) => s.key === x.target.value)?.label ?? x.target.value;
                  ed.change({ canon_status: x.target.value }, { canon_status: x.target.value, canon_label: label });
                }}
              >
                {(ed.statuses.length ? ed.statuses : [{ key: e.canon_status, label: e.canon_label }]).map((s) => (
                  <option key={s.key} value={s.key}>
                    {s.label}
                  </option>
                ))}
              </select>
            </dd>
          </div>
        </dl>
      ) : (
        !box && (
          <dl className="infobox">
            <div>
              <dt>{T.common.canonStatus}</dt>
              <dd>{e.canon_label}</dd>
            </div>
          </dl>
        )
      )}
      {(ed.editing || e.aliases.length > 0) && <h2 className="side-heading">{T.entry.aliases}</h2>}
      <Chips words={T.entry.alias} items={e.aliases} editing={ed.editing} onChange={(v) => shared(setAliases(e.id, v), { aliases: v })} />
      {(ed.editing || e.tags.length > 0) && <h2 className="side-heading">{T.common.tags}</h2>}
      <Chips words={T.entry.tag} items={e.tags} editing={ed.editing} onChange={(v) => shared(setTags(e.id, v), { tags: v })} />
      {problem("") && <p className="field-problem">{problem("")}</p>}
      {kept.length > 0 && (
        <>
          <h2 className="side-heading">{T.files.kept}</h2>
          <ul className="tree">
            {([[KEPT.pictures, T.files.pictureCount, kept.filter((a) => a.picture).length], [KEPT.files, T.files.fileCount, kept.filter((a) => !a.picture).length]] as const).map(
              ([id, words, n]) =>
                n > 0 && (
                  <li key={id}>
                    <button type="button" className="tree-item leaf link" onClick={() => onJump(id)}>
                      {words(n)}
                    </button>
                  </li>
                ),
            )}
          </ul>
        </>
      )}
      <h2 className="side-heading">{T.entry.linkedFrom}</h2>
      {e.linked_from.length === 0 ? (
        <p className="side-empty">{T.entry.noLinks}</p>
      ) : (
        <ul className="tree">
          {e.linked_from.map((l) => (
            <li key={l.id}>
              <button type="button" className="tree-item leaf link" onClick={() => onOpen(l)}>
                {named(l.name)}
              </button>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

/** Permanent deletion: confirmed first, and refused with the list of what still links here. */
export function DeleteDialog({ entry, onClose, onDeleted }: { entry: Entry; onClose: () => void; onDeleted: () => void }) {
  const [outcome, setOutcome] = useState<DeleteOutcome | null>(null);
  const [error, setError] = useState<string | null>(null);
  const title = T.entry.deleteAsk(named(entry.name));
  const first = useRef<HTMLButtonElement>(null);
  useDialogFocus(first);
  // The Delete button goes away with the answer.
  useEffect(() => {
    if (outcome) first.current?.focus();
  }, [outcome]);
  return (
    <div
      className="dialog-backdrop"
      onKeyDown={(e) => {
        if (e.key === "Escape") onClose();
        keepFocus(e);
      }}
    >
      <div className="dialog" role="dialog" aria-modal="true" aria-label={title}>
        <h2>{title}</h2>
        {outcome && !outcome.deleted ? (
          <>
            <p role="alert">{T.entry.deleteRefused}</p>
            <ul>
              {outcome.referrers.map((r) => (
                <li key={`${r.id}|${r.via}`}>
                  <strong>{named(r.name)}</strong> <span className="muted">({r.via})</span>
                </li>
              ))}
            </ul>
          </>
        ) : (
          <p>{T.entry.deleteHow}</p>
        )}
        {error && <p role="alert" className="field-problem">{error}</p>}
        <div className="row">
          <button type="button" ref={first} className="ghost" onClick={onClose}>
            {outcome ? T.common.close : T.common.cancel}
          </button>
          {!outcome && (
            <button
              type="button"
              className="primary danger"
              onClick={() =>
                deleteEntry(entry.id)
                  .then((o) => (o.deleted ? onDeleted() : setOutcome(o)))
                  .catch((err) => setError(errorMessage(err)))
              }
            >
              {T.common.delete}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
