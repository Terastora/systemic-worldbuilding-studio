// The only module that talks to the Tauri backend. Types come from Rust via ts-rs (src/bindings).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { CoreErrorDto } from "./bindings/CoreErrorDto";
import type { CoreEvent } from "./bindings/CoreEvent";
import type { UniverseInfo } from "./bindings/UniverseInfo";

export type { CoreErrorDto, CoreEvent, UniverseInfo };

export const createUniverse = (path: string, name: string) =>
  invoke<UniverseInfo>("create_universe", { path, name });

export const openUniverse = (path: string) => invoke<UniverseInfo>("open_universe", { path });

export const onCoreEvent = (cb: (event: CoreEvent) => void): Promise<() => void> =>
  listen<CoreEvent>("core-event", (e) => cb(e.payload));

/** Commands reject with a serialised CoreError; anything else becomes a generic message. */
export function errorMessage(err: unknown): string {
  if (err && typeof err === "object" && "message" in err) return String((err as CoreErrorDto).message);
  return String(err);
}
