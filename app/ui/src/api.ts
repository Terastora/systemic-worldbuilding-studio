// The only module that talks to the Tauri backend. Types come from Rust via ts-rs (src/bindings).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Category } from "./bindings/Category";
import type { CoreErrorDto } from "./bindings/CoreErrorDto";
import type { CanonStatus } from "./bindings/CanonStatus";
import type { ChangeOp } from "./bindings/ChangeOp";
import type { DeleteOutcome } from "./bindings/DeleteOutcome";
import type { EntryPatch } from "./bindings/EntryPatch";
import type { FieldError } from "./bindings/FieldError";
import type { SavedEntry } from "./bindings/SavedEntry";
import type { CoreEvent } from "./bindings/CoreEvent";
import type { FieldDef } from "./bindings/FieldDef";
import type { FieldKind } from "./bindings/FieldKind";
import type { TypeInfo } from "./bindings/TypeInfo";
import type { Entry } from "./bindings/Entry";
import type { EntrySummary } from "./bindings/EntrySummary";
import type { LinkTarget } from "./bindings/LinkTarget";
import type { TimelineInfo } from "./bindings/TimelineInfo";
import type { UniverseInfo } from "./bindings/UniverseInfo";
import type { UniverseSummary } from "./bindings/UniverseSummary";

export type { CanonStatus, ChangeOp, DeleteOutcome, EntryPatch, FieldDef, FieldError, FieldKind, SavedEntry, TypeInfo };
export type { Category, CoreErrorDto, CoreEvent, Entry, EntrySummary, LinkTarget, TimelineInfo, UniverseInfo, UniverseSummary };

/** Recently opened universes, newest first; archived ones only when asked. */
export const listUniverses = (showArchived: boolean) =>
  invoke<UniverseSummary[]>("list_universes", { showArchived });

/** Creates `<parent>/<name>` and opens it; `template` copies another universe's structure, not its entries. */
export const createUniverse = (parent: string, name: string, template: string | null, yearDays: number | null = null) =>
  invoke<UniverseInfo>("create_universe", { parent, name, template, yearDays });

export const openUniverse = (path: string) => invoke<UniverseInfo>("open_universe", { path });
export const closeUniverse = () => invoke<void>("close_universe");
export const duplicateUniverse = (path: string) => invoke<UniverseInfo>("duplicate_universe", { path });
export const setArchived = (path: string, archived: boolean) => invoke<void>("set_archived", { path, archived });
/** Removes the list entry only; the folder is untouched. */
export const forgetUniverse = (path: string) => invoke<void>("forget_universe", { path });

// Workspace reads on the open universe, resolved in the given timeline.
export const listTimelines = () => invoke<TimelineInfo[]>("list_timelines");
export const listCategories = (timeline: string) => invoke<Category[]>("list_categories", { timeline });
export const listEntries = (timeline: string, typeId: string) =>
  invoke<EntrySummary[]>("list_entries", { timeline, typeId });
export const getEntry = (timeline: string, id: string) => invoke<Entry | null>("get_entry", { timeline, id });

// Entity types (#8). Field edits are previewed, then applied against the version they were made on.
export const createType = (name: string, parent: string | null) => invoke<TypeInfo>("create_type", { name, parent });
export const getType = (id: string) => invoke<TypeInfo>("get_type", { id });
export const renameType = (id: string, name: string) => invoke<void>("rename_type", { id, name });
export const setTypeParent = (id: string, parent: string | null) => invoke<void>("set_type_parent", { id, parent });
export const deleteType = (id: string) => invoke<void>("delete_type", { id });
export const previewTypeChange = (id: string, fields: FieldDef[], baseVersion: number) =>
  invoke<ChangeOp[]>("preview_type_change", { id, fields, baseVersion });
export const applyTypeChange = (id: string, fields: FieldDef[], baseVersion: number) =>
  invoke<TypeInfo>("apply_type_change", { id, fields, baseVersion });

// Entries (#9). Saves go to one timeline; aliases, tags and archiving are shared by all timelines.
export const createEntry = (typeId: string, timeline: string, name: string) =>
  invoke<Entry>("create_entry", { typeId, timeline, name });
export const updateEntry = (timeline: string, id: string, patch: EntryPatch) =>
  invoke<SavedEntry>("update_entry", { timeline, id, patch });
export const setAliases = (id: string, aliases: string[]) => invoke<void>("set_aliases", { id, aliases });
export const setTags = (id: string, tags: string[]) => invoke<void>("set_tags", { id, tags });
export const archiveEntry = (id: string) => invoke<void>("archive_entry", { id });
export const restoreEntry = (id: string) => invoke<void>("restore_entry", { id });
export const listArchived = (timeline: string, typeId: string) =>
  invoke<EntrySummary[]>("list_archived", { timeline, typeId });
export const deleteEntry = (id: string) => invoke<DeleteOutcome>("delete_entry", { id });
export const listLinkTargets = (timeline: string, typeId: string | null) =>
  invoke<EntrySummary[]>("list_link_targets", { timeline, typeId });
/** Entries to link to, by name or alias (#20). */
export const findEntries = (timeline: string, text: string) => invoke<LinkTarget[]>("find_entries", { timeline, text });
export const calendarYearDays = () => invoke<number>("calendar_year_days");
export const listCanonStatuses = () => invoke<CanonStatus[]>("list_canon_statuses");

/** What the open page must save before the window closes; the workspace sets it. */
export const beforeClose: { save: () => Promise<void> } = { save: async () => {} };
/** On a close request, save what is waiting, then let the window close. */
export const onCloseRequest = (): Promise<() => void> =>
  listen("save-before-close", () => {
    beforeClose
      .save()
      .catch(() => {})
      .finally(() => void invoke("finish_close"));
  });

export const onCoreEvent = (cb: (event: CoreEvent) => void): Promise<() => void> =>
  listen<CoreEvent>("core-event", (e) => cb(e.payload));

/** Commands reject with a serialised CoreError; anything else becomes a generic message. */
export function errorMessage(err: unknown): string {
  if (err && typeof err === "object" && "message" in err) return String((err as CoreErrorDto).message);
  return String(err);
}
