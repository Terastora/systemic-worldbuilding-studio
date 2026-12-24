// The only module that talks to the Tauri backend. Types come from Rust via ts-rs (src/bindings).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Attached } from "./bindings/Attached";
import type { Attachment } from "./bindings/Attachment";
import type { AttachmentEdit } from "./bindings/AttachmentEdit";
import type { BackupInfo } from "./bindings/BackupInfo";
import type { Category } from "./bindings/Category";
import type { CoreErrorDto } from "./bindings/CoreErrorDto";
import type { CanonStatus } from "./bindings/CanonStatus";
import type { ChangeOp } from "./bindings/ChangeOp";
import type { Checked } from "./bindings/Checked";
import type { DateLook } from "./bindings/DateLook";
import type { DatePlace } from "./bindings/DatePlace";
import type { DeleteOutcome } from "./bindings/DeleteOutcome";
import type { EntryPatch } from "./bindings/EntryPatch";
import type { Explained } from "./bindings/Explained";
import type { ExportInfo } from "./bindings/ExportInfo";
import type { FieldError } from "./bindings/FieldError";
import type { SavedEntry } from "./bindings/SavedEntry";
import type { CoreEvent } from "./bindings/CoreEvent";
import type { FieldDef } from "./bindings/FieldDef";
import type { FieldKind } from "./bindings/FieldKind";
import type { TypeInfo } from "./bindings/TypeInfo";
import type { Entry } from "./bindings/Entry";
import type { EntryFiles } from "./bindings/EntryFiles";
import type { EntrySummary } from "./bindings/EntrySummary";
import type { FiledMatches } from "./bindings/FiledMatches";
import type { Filing } from "./bindings/Filing";
import type { Folder } from "./bindings/Folder";
import type { Folders } from "./bindings/Folders";
import type { Framing } from "./bindings/Framing";
import type { Graph } from "./bindings/Graph";
import type { GraphEdge } from "./bindings/GraphEdge";
import type { GraphNode } from "./bindings/GraphNode";
import type { GraphPreset } from "./bindings/GraphPreset";
import type { GraphQuery } from "./bindings/GraphQuery";
import type { HistoryInfo } from "./bindings/HistoryInfo";
import type { LinkTarget } from "./bindings/LinkTarget";
import type { Moment } from "./bindings/Moment";
import type { PastAttachment } from "./bindings/PastAttachment";
import type { Position } from "./bindings/Position";
import type { PastEntry } from "./bindings/PastEntry";
import type { Related } from "./bindings/Related";
import type { RelatedPair } from "./bindings/RelatedPair";
import type { RelationshipPatch } from "./bindings/RelationshipPatch";
import type { RelationshipType } from "./bindings/RelationshipType";
import type { Revision } from "./bindings/Revision";
import type { SearchHit } from "./bindings/SearchHit";
import type { SearchQuery } from "./bindings/SearchQuery";
import type { SearchResults } from "./bindings/SearchResults";
import type { TimelineInfo } from "./bindings/TimelineInfo";
import type { UniverseInfo } from "./bindings/UniverseInfo";
import type { UniverseSummary } from "./bindings/UniverseSummary";
import type { UnusedFile } from "./bindings/UnusedFile";
import type { ViewAt } from "./bindings/ViewAt";
import type { ViewDate } from "./bindings/ViewDate";
import type { UnusedFiles } from "./bindings/UnusedFiles";
import { T } from "./texts";

export type { CanonStatus, ChangeOp, DeleteOutcome, EntryPatch, FieldDef, FieldError, FieldKind, SavedEntry, TypeInfo };
export type { BackupInfo, Category, CoreErrorDto, CoreEvent, Entry, EntryFiles, EntrySummary, ExportInfo, HistoryInfo, LinkTarget, Moment, PastEntry, Position, Related, RelatedPair, RelationshipPatch, RelationshipType, Revision, SearchHit, SearchQuery, SearchResults, TimelineInfo, UniverseInfo, UniverseSummary, UnusedFiles };
export type { Attachment, AttachmentEdit, Framing, PastAttachment, UnusedFile };
export type { ViewAt, ViewDate };
export type { FiledMatches, Filing, Folder, Folders };
export type { Graph, GraphEdge, GraphNode, GraphPreset, GraphQuery };

/**
 * Writes are counted here, where they all pass: an offer to undo a folder change is only good while none has begun
 * since, and what lists entries reads again once one is done.
 */
let began = 0;
let done = 0;
let at = 0;
const listening = new Set<() => void>();
const tell = () => listening.forEach((changed) => changed());
export const changes = {
  subscribe: (changed: () => void) => {
    listening.add(changed);
    return () => void listening.delete(changed);
  },
  began: () => began,
  done: () => done,
  /** When the last one was done (ms). */
  at: () => at,
};

/**
 * The date the world is looked at (#26), or null for all of time. It is kept here, where every reading passes, so that
 * none can forget it. It is for reading only: whatever is written leaves it first.
 */
let view: ViewDate | null = null;
let turn = 0;
const viewing = new Set<() => void>();
const look = (next: ViewDate | null) => {
  if (!view && !next) return;
  view = next;
  turn++;
  viewing.forEach((changed) => changed());
};
export const asOf = {
  subscribe: (changed: () => void) => {
    viewing.add(changed);
    return () => void viewing.delete(changed);
  },
  now: () => view,
  /** Counts its changes: what was read before one has to be read again. */
  turn: () => turn,
  enter: (next: ViewDate) => look(next),
  leave: () => look(null),
};
const read = <T,>(command: string, args: Record<string, unknown>) => invoke<T>(command, view ? { ...args, at: view.at } : args);
/** What is shown at a date lacks the dates that come after it: saved as it is, they would be lost. */
const whole = <T,>(save: () => Promise<T>): Promise<T> => (view ? Promise.reject(new Error(T.asOf.readOnly)) : save());

const write = <T,>(command: string, args?: Record<string, unknown> | Uint8Array) => {
  asOf.leave();
  began++;
  tell();
  return Promise.resolve(args === undefined ? invoke<T>(command) : invoke<T>(command, args)).finally(() => {
    done++;
    at = Date.now();
    tell();
  });
};

/** Recently opened universes, newest first; archived ones only when asked. */
export const listUniverses = (showArchived: boolean) =>
  invoke<UniverseSummary[]>("list_universes", { showArchived });

/** Creates `<parent>/<name>` and opens it; `template` copies another universe's structure, not its entries. */
export const createUniverse = (parent: string, name: string, template: string | null, yearDays: number | null = null) =>
  invoke<UniverseInfo>("create_universe", { parent, name, template, yearDays });

export const openUniverse = (path: string) => invoke<UniverseInfo>("open_universe", { path });
export const closeUniverse = () => invoke<void>("close_universe");
export const duplicateUniverse = (path: string) => invoke<UniverseInfo>("duplicate_universe", { path });
export const renameUniverse = (path: string, name: string) => invoke<UniverseInfo>("rename_universe", { path, name });
export const setArchived = (path: string, archived: boolean) => invoke<void>("set_archived", { path, archived });
/** Removes the list entry only; the folder is untouched. */
export const forgetUniverse = (path: string) => invoke<void>("forget_universe", { path });

// Workspace reads on the open universe, resolved in the given timeline.
export const listTimelines = () => invoke<TimelineInfo[]>("list_timelines");
export const listCategories = (timeline: string) => read<Category[]>("list_categories", { timeline });
export const listEntries = (timeline: string, typeId: string) =>
  read<EntrySummary[]>("list_entries", { timeline, typeId });
export const getEntry = (timeline: string, id: string) => read<Entry | null>("get_entry", { timeline, id });

// The author's folders. Every change answers with what it did, for `undoFiling`.
let filing = 0;
/** Whether a change to the folders has yet to answer: until then there is no telling what undo would take back. */
export const filingNow = () => filing > 0;
const file = (command: string, args: Record<string, unknown>) => {
  filing++;
  return write<Filing>(command, args).finally(() => filing--);
};
export const listFolders = (timeline: string) => read<Folders>("folders", { timeline });
/** `folder`: null for the entries that are in none. */
export const folderEntries = (timeline: string, folder: string | null) => read<EntrySummary[]>("folder_entries", { timeline, folder });
export const filterFiled = (timeline: string, text: string) => read<FiledMatches>("filter_filed", { timeline, text });
export const createFolder = (name: string, parent: string | null) => file("create_folder", { name, parent });
export const renameFolder = (id: string, name: string) => file("rename_folder", { id, name });
export const moveToFolder = (entries: string[], folders: string[], to: string | null) => file("move_to_folder", { entries, folders, to });
export const deleteFolder = (id: string) => file("delete_folder", { id });
export const undoFiling = (filing: Filing) => file("undo_filing", { filing });

// Entity types (#8). Field edits are previewed, then applied against the version they were made on.
export const createType = (name: string, parent: string | null) => write<TypeInfo>("create_type", { name, parent });
export const getType = (id: string) => invoke<TypeInfo>("get_type", { id });
export const renameType = (id: string, name: string) => write<void>("rename_type", { id, name });
export const setTypeParent = (id: string, parent: string | null) => write<void>("set_type_parent", { id, parent });
export const deleteType = (id: string) => write<void>("delete_type", { id });
export const previewTypeChange = (id: string, fields: FieldDef[], baseVersion: number) =>
  invoke<ChangeOp[]>("preview_type_change", { id, fields, baseVersion });
/** Tries the calculation of one of `fields`, which may all be unsaved. */
export const checkCalculation = (timeline: string, typeId: string, fields: FieldDef[], fieldId: string) =>
  invoke<Checked>("check_calculation", { timeline, typeId, fields, fieldId });
/** `fields`, which may all be unsaved, with another key for one of them, also in their calculations. */
export const withNewKey = (typeId: string, fields: FieldDef[], fieldId: string, key: string) => invoke<FieldDef[]>("with_new_key", { typeId, fields, fieldId, key });
export const explainCalculation = (timeline: string, id: string, key: string) =>
  read<Explained>("explain_calculation", { timeline, id, key });
export const applyTypeChange = (id: string, fields: FieldDef[], baseVersion: number) =>
  write<TypeInfo>("apply_type_change", { id, fields, baseVersion });

// Entries (#9). Saves go to one timeline; aliases, tags and archiving are shared by all timelines.
export const createEntry = (typeId: string, timeline: string, name: string) =>
  write<Entry>("create_entry", { typeId, timeline, name });
export const updateEntry = (timeline: string, id: string, patch: EntryPatch) =>
  whole(() => write<SavedEntry>("update_entry", { timeline, id, patch }));
export const setAliases = (id: string, aliases: string[]) => write<void>("set_aliases", { id, aliases });
export const setTags = (id: string, tags: string[]) => write<void>("set_tags", { id, tags });
export const archiveEntry = (id: string) => write<void>("archive_entry", { id });
export const restoreEntry = (id: string) => write<void>("restore_entry", { id });
export const listArchived = (timeline: string, typeId: string) =>
  read<EntrySummary[]>("list_archived", { timeline, typeId });
export const deleteEntry = (id: string) => write<DeleteOutcome>("delete_entry", { id });
export const listLinkTargets = (timeline: string, typeId: string | null) =>
  invoke<EntrySummary[]>("list_link_targets", { timeline, typeId });
/** Entries to link to, by name or alias (#20); with `types`, only of those types and their child types. */
export const findEntries = (timeline: string, text: string, types: string[] = []) =>
  invoke<LinkTarget[]>("find_entries", { timeline, text, types });
/** Search (#11): every word must be found, and every filter given must hold. */
export const search = (timeline: string, query: SearchQuery) => invoke<SearchResults>("search", { timeline, query });
export const listTags = () => invoke<string[]>("list_tags");
/** How words typed as a date are understood; nothing is saved. */
export const lookAtDate = (text: string, place: DatePlace) => invoke<DateLook>("look_at_date", { text, place });
/** How a view of the world at a date is named, and the years around it; refuses what isn't one date. */
export const viewDate = (at: ViewAt) => invoke<ViewDate>("view_date", { at });
/** The same for a date that stands somewhere already. */
export const viewDateOf = (place: DatePlace) => invoke<ViewDate>("view_date_of", { place });
export const listCanonStatuses = () => invoke<CanonStatus[]>("list_canon_statuses");

// Kinds of relationship (#21): shared by all timelines. An empty id saves a new one.
export const relationshipTypes = () => invoke<RelationshipType[]>("relationship_types");
export const saveRelationshipType = (kind: RelationshipType) => write<RelationshipType>("save_relationship_type", { kind });
/** What would be pointed out if it were saved; refuses what saving would refuse. */
export const previewRelationshipType = (kind: RelationshipType) => invoke<ChangeOp[]>("preview_relationship_type", { kind });
export const deleteRelationshipType = (id: string) => write<void>("delete_relationship_type", { id });
// Relationships as they read from one entry's page. Changes go to one timeline.
export const relationships = (timeline: string, entry: string) => read<Related[]>("relationships", { timeline, entry });
/** What happened to an entry in its world, earliest first. */
export const chronology = (timeline: string, entry: string) => read<Moment[]>("chronology", { timeline, entry });
/** Up to `limit` real pairs of a kind, as examples of how it reads. */
export const relationshipsOfKind = (timeline: string, kind: string, limit: number) => invoke<RelatedPair[]>("relationships_of_kind", { timeline, kind, limit });
/** `inverse`: the other entry is the source ("ruled by"). */
export const addRelationship = (timeline: string, entry: string, kind: string, inverse: boolean, other: string) =>
  write<Related>("add_relationship", { timeline, entry, kind, inverse, other });
export const updateRelationship = (timeline: string, entry: string, id: string, patch: RelationshipPatch) =>
  whole(() => write<Related>("update_relationship", { timeline, entry, id, patch }));
export const removeRelationship = (timeline: string, id: string) => write<void>("remove_relationship", { timeline, id });
/** Back to the parent timeline's version; also brings back one that was removed here. */
export const inheritRelationship = (timeline: string, id: string) => write<void>("inherit_relationship", { timeline, id });
/** The ties around an entry (#22), step by step. */
export const neighbourhood = (timeline: string, query: GraphQuery) => invoke<Graph>("neighbourhood", { timeline, query });
/** Saved views of the chart of ties, by name. */
export const graphPresets = () => invoke<GraphPreset[]>("graph_presets");
/** An empty id adds one; the id of a deleted one brings it back. */
export const saveGraphPreset = (preset: GraphPreset) => write<GraphPreset>("save_graph_preset", { preset });
export const deleteGraphPreset = (id: string) => write<void>("delete_graph_preset", { id });

// Pictures (#24), by owner; see pictures.tsx.
export const listPictures = () => invoke<Record<string, string | null>>("list_pictures");
/** How the author placed them; one that isn't here stands as the app draws it. */
export const listFramings = () => invoke<Record<string, Framing>>("list_framings");
/** `sha256`: the picture the author saw; another chosen meanwhile is left alone. */
export const setFraming = (owner: string, sha256: string, framing: Framing) => write<void>("set_framing", { owner, sha256, framing });
export const pictureData = (owner: string) => invoke<ArrayBuffer>("picture_data", { owner });
export const clearPicture = (owner: string) => write<void>("clear_picture", { owner });
export const unusedFiles = () => invoke<UnusedFiles>("unused_files");
/** Sends the file as it is, after one line saying whose it is and the file's name. */
async function sendFile<T>(command: string, owner: string, file: File, tooLarge: string) {
  if (file.size > 40 * 1024 * 1024) throw new Error(tooLarge);
  const head = new TextEncoder().encode(`${JSON.stringify([owner, file.name])}\n`);
  const body = new Uint8Array(head.length + file.size);
  body.set(head);
  const bytes = await file.arrayBuffer().catch(() => Promise.reject(new Error(T.files.unreadable)));
  body.set(new Uint8Array(bytes), head.length);
  return write<T>(command, body);
}
export const setPicture = (owner: string, file: File) => sendFile<void>("set_picture", owner, file, T.pictures.tooLarge);

// Pictures and files attached to entries (#24), the same in every timeline; see files.ts, which keeps the writes in order.
export const attach = (id: string, file: File) => sendFile<Attached>("attach", id, file, T.files.tooLarge);
/** The entry's whole list. `known`: the files the change was made on; only of these is one that isn't in `list` removed. */
export const setAttachments = (id: string, known: string[], list: AttachmentEdit[]) => write<Attachment[]>("set_attachments", { id, known, list });
/** A stored picture's bytes; anything else is refused. */
export const assetData = (sha256: string) => invoke<ArrayBuffer>("asset_data", { sha256 });
/** Into the Downloads folder; answers with where the copy is. */
export const saveCopy = (id: string, sha256: string) => invoke<string>("save_copy", { id, sha256 });
/** Shows a stored picture for an owner, as `setPicture` does a new one; `null`, for a background: the drawn map, whatever else has a picture. */
export const useAsPicture = (owner: string, sha256: string | null) => write<void>("use_as_picture", { owner, sha256 });
/** `files`: their `file` from `unusedFiles`. For good. */
export const deleteUnusedFiles = (files: string[]) => write<void>("delete_unused_files", { files });

// Backups (#12), by universe folder. A restore always makes a new folder.
export const listBackups = (path: string) => invoke<BackupInfo[]>("list_backups", { path });
/** Into the universe's own backups folder unless `folder` is given. */
export const backUp = async (path: string, folder: string | null = null) => {
  await beforeClose.save();
  return invoke<BackupInfo>("back_up", { path, folder });
};
/** `folder` is where the new folder goes; next to the original if not given. */
export const restoreBackup = (archive: string, folder: string | null = null) => invoke<UniverseInfo>("restore_backup", { archive, folder });
/** The open export (#13): a new folder with one JSON file, its schema and the pictures. */
export const exportUniverse = async (path: string, folder: string | null = null, history = false) => {
  await beforeClose.save();
  return invoke<ExportInfo>("export_universe", { path, folder, history });
};
export const exportedText = (e: ExportInfo) => T.export.exported(e.entries, e.pictures, e.path, e.missing);
/** The copy of the entries as text files, and whether the open universe has one. */
export const entryFiles = () => invoke<EntryFiles>("entry_files");
export const setEntryFiles = (on: boolean) => invoke<EntryFiles>("set_entry_files", { on });
export const backupsKept = () => invoke<number>("backups_kept");
export const setBackupsKept = (keep: number) => invoke<void>("set_backups_kept", { keep });

// Closing the window: the core asks the page, which answers with one of these.
/** Everything is saved: close it now. */
export const finishClose = () => invoke<void>("finish_close");
/** It takes longer than the five seconds the core gives; ten minutes from now at most. */
export const holdClose = () => invoke<void>("hold_close").catch(() => {});
/** The window stays open. */
export const cancelClose = () => invoke<void>("cancel_close").catch(() => {});

export const nothingOpen = { save: async () => {}, close: () => void finishClose() };
/** `save`: what the open page must save before a backup or an export; `close`: what it does when the window is to be closed. The workspace sets both. */
export const beforeClose: { save: () => Promise<void>; close: () => void } = { ...nothingOpen };
export const onCloseRequest = (): Promise<() => void> => listen("save-before-close", () => beforeClose.close());

export const onCoreEvent = (cb: (event: CoreEvent) => void): Promise<() => void> =>
  listen<CoreEvent>("core-event", (e) => cb(e.payload));

/** Commands reject with a serialised CoreError; anything else becomes a generic message. */
export function errorMessage(err: unknown): string {
  if (err && typeof err === "object" && "message" in err) return String((err as CoreErrorDto).message);
  return String(err);
}

// Revision history (#10).
/** The saves of the version the timeline shows, newest first; the first is the present state. */
export const entryHistory = (timeline: string, id: string) => invoke<Revision[]>("entry_history", { timeline, id });
export const pastEntry = (timeline: string, id: string, seq: number) => invoke<PastEntry>("past_entry", { timeline, id, seq });
/** `archiving` (undo): also puts the entry in or out of the archive, as it was then. */
export const restoreRevision = (timeline: string, id: string, seq: number, archiving = false) =>
  write<SavedEntry>("restore_revision", { timeline, id, seq, archiving });
export const historyInfo = () => invoke<HistoryInfo>("history_info");
/** What keeping only `days` would delete now. */
export const historyOlderThan = (days: number) => invoke<HistoryInfo>("history_older_than", { days });
/** `null` keeps everything; anything else also deletes what is older. */
export const setHistoryDays = (days: number | null) => invoke<HistoryInfo>("set_history_days", { days });
