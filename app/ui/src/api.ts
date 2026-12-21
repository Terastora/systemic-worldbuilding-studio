// The only module that talks to the Tauri backend. Types come from Rust via ts-rs (src/bindings).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Category } from "./bindings/Category";
import type { CoreErrorDto } from "./bindings/CoreErrorDto";
import type { ChangeOp } from "./bindings/ChangeOp";
import type { CoreEvent } from "./bindings/CoreEvent";
import type { FieldDef } from "./bindings/FieldDef";
import type { FieldKind } from "./bindings/FieldKind";
import type { TypeInfo } from "./bindings/TypeInfo";
import type { Entry } from "./bindings/Entry";
import type { EntrySummary } from "./bindings/EntrySummary";
import type { TimelineInfo } from "./bindings/TimelineInfo";
import type { UniverseInfo } from "./bindings/UniverseInfo";
import type { UniverseSummary } from "./bindings/UniverseSummary";

export type { ChangeOp, FieldDef, FieldKind, TypeInfo };
export type { Category, CoreErrorDto, CoreEvent, Entry, EntrySummary, TimelineInfo, UniverseInfo, UniverseSummary };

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

export const onCoreEvent = (cb: (event: CoreEvent) => void): Promise<() => void> =>
  listen<CoreEvent>("core-event", (e) => cb(e.payload));

/** Commands reject with a serialised CoreError; anything else becomes a generic message. */
export function errorMessage(err: unknown): string {
  if (err && typeof err === "object" && "message" in err) return String((err as CoreErrorDto).message);
  return String(err);
}
