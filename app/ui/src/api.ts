// The only module that talks to the Tauri backend. Types come from Rust via ts-rs (src/bindings).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { CoreErrorDto } from "./bindings/CoreErrorDto";
import type { CoreEvent } from "./bindings/CoreEvent";
import type { UniverseInfo } from "./bindings/UniverseInfo";
import type { UniverseSummary } from "./bindings/UniverseSummary";

export type { CoreErrorDto, CoreEvent, UniverseInfo, UniverseSummary };

/** Recently opened universes, newest first; archived ones only when asked. */
export const listUniverses = (showArchived: boolean) =>
  invoke<UniverseSummary[]>("list_universes", { showArchived });

/** Creates `<parent>/<name>` and opens it; `template` copies another universe's structure, not its entries. */
export const createUniverse = (parent: string, name: string, template: string | null) =>
  invoke<UniverseInfo>("create_universe", { parent, name, template });

export const openUniverse = (path: string) => invoke<UniverseInfo>("open_universe", { path });
export const closeUniverse = () => invoke<void>("close_universe");
export const duplicateUniverse = (path: string) => invoke<UniverseInfo>("duplicate_universe", { path });
export const setArchived = (path: string, archived: boolean) => invoke<void>("set_archived", { path, archived });
/** Removes the list entry only; the folder is untouched. */
export const forgetUniverse = (path: string) => invoke<void>("forget_universe", { path });

export const onCoreEvent = (cb: (event: CoreEvent) => void): Promise<() => void> =>
  listen<CoreEvent>("core-event", (e) => cb(e.payload));

/** Commands reject with a serialised CoreError; anything else becomes a generic message. */
export function errorMessage(err: unknown): string {
  if (err && typeof err === "object" && "message" in err) return String((err as CoreErrorDto).message);
  return String(err);
}
