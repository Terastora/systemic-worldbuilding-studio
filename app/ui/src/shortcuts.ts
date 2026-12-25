import { useSyncExternalStore } from "react";
import { T } from "./texts";

/** Every command that can have a shortcut, with the one it starts with. */
export const COMMANDS = {
  palette: "Ctrl+Shift+P",
  search: "Ctrl+Shift+F",
  undo: "Ctrl+Z",
  redo: "Ctrl+Y",
  edit: "Ctrl+Shift+E",
  history: "Ctrl+Shift+H",
  back: "Alt+Left",
  forward: "Alt+Right",
  overview: "Alt+Home",
  closePage: "Ctrl+W",
  details: "Ctrl+Shift+D",
  view: "Ctrl+Shift+L",
  contents: "Ctrl+Shift+O",
  asOf: "Ctrl+Shift+Y",
  newEntry: "Ctrl+Shift+N",
  theme: "",
} as const;
export type CommandId = keyof typeof COMMANDS;
export type Shortcuts = Record<CommandId, string>;
const IDS = Object.keys(COMMANDS) as CommandId[];

/** What the text editor and text boxes use themselves. */
const WRITING = new Set("A B C E I K U V X".split(" ").map((k) => `Ctrl+${k}`).concat(["Ctrl+Shift+B", "Ctrl+Shift+S", "Ctrl+Shift+V", "Ctrl+Shift+Z", "Ctrl+Enter", "Ctrl+Backspace", "Ctrl+Delete", "Ctrl+Home", "Ctrl+End", "Ctrl+Left", "Ctrl+Right", "Ctrl+Shift+Left", "Ctrl+Shift+Right", "Ctrl+Shift+Home", "Ctrl+Shift+End", "Ctrl+Y", "Ctrl+Z", "Ctrl+Shift+7", "Ctrl+Shift+8", "Ctrl+Shift+9", "Ctrl+/", "Ctrl+[", "Ctrl+]", "Ctrl+Shift+K", "Alt+Up", "Alt+Down", "Alt+L"]));

type Press = Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "altKey" | "shiftKey"> & { code?: string };
/** Typing never makes these. */
const SAFE = /^(Ctrl|Alt)\+|^(Shift\+)?F\d+$/;
/** The keys pressed, as text ("Ctrl+Shift+F"); null while only Ctrl, Alt or Shift are down. */
export function keysOf(e: Press): string | null {
  if (["Control", "Shift", "Alt", "Meta", "AltGraph", "Dead", "Unidentified", "Process"].includes(e.key)) return null;
  // The key's place counts for digits, which Shift turns into other characters, and where letters aren't Latin.
  const [, letter, digit] = /^(?:Key([A-Z])|Digit(\d))$/.exec(e.code ?? "") ?? [];
  const placed = (e.ctrlKey || e.metaKey || e.altKey) && (digit ?? (/^[^\x00-\x7f]$/.test(e.key) ? letter : undefined));
  const key = placed ? placed : e.key === " " ? "Space" : e.key.length === 1 ? e.key.toUpperCase() : e.key.replace("Arrow", "");
  return [(e.ctrlKey || e.metaKey) && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", key].filter(Boolean).join("+");
}

/** Why these keys can't be `id`'s shortcut, or null if they can. */
export function refusal(keys: string, id: CommandId, all: Shortcuts): string | null {
  if (keys === COMMANDS[id]) return taken(keys, id, all);
  if (keys.startsWith("Ctrl+Alt+")) return T.commands.altGr;
  if (!SAFE.test(keys)) return T.commands.needsCtrl;
  if (WRITING.has(keys)) return T.commands.writing(keys);
  if (/^(Alt\+(F4|Tab|Space|Escape)|Shift\+F10)$/.test(keys)) return T.commands.system(keys);
  return taken(keys, id, all);
}
function taken(keys: string, id: CommandId, all: Shortcuts) {
  const other = IDS.find((x) => x !== id && all[x] === keys);
  return other ? T.commands.taken(keys, T.commands.names[other]) : null;
}

const STORE = "sws.shortcuts";
const listeners = new Set<() => void>();
let cached: { text: string | null; value: Shortcuts } | undefined;
function current(): Shortcuts {
  const text = localStorage.getItem(STORE);
  if (cached?.text === text) return cached.value;
  let own: Record<string, unknown> = {};
  try {
    own = Object(JSON.parse(text ?? "{}"));
  } catch {
    // A damaged choice counts as none.
  }
  const kept = (id: CommandId) => own[id] === "" || (typeof own[id] === "string" && SAFE.test(own[id]));
  // A later version's new command doesn't take keys the author has given to another.
  const theirs = new Set(IDS.filter(kept).map((id) => own[id]));
  const value = Object.fromEntries(IDS.map((id) => [id, kept(id) ? own[id] : theirs.has(COMMANDS[id]) ? "" : COMMANDS[id]])) as Shortcuts;
  cached = { text, value };
  return value;
}
/** Every command's shortcut ("" for none); the author's choices are kept in local storage, on this computer. */
export const useShortcuts = () =>
  useSyncExternalStore((changed) => {
    listeners.add(changed);
    return () => void listeners.delete(changed);
  }, current);
/** Without `keys`, everything goes back to how it was. */
export function setShortcut(id?: CommandId, keys = "") {
  if (!id) localStorage.removeItem(STORE);
  else {
    // Only what differs is kept, so a later version's better default reaches everyone else.
    const all = { ...current(), [id]: keys };
    localStorage.setItem(STORE, JSON.stringify(Object.fromEntries(IDS.filter((x) => all[x] !== COMMANDS[x]).map((x) => [x, all[x]]))));
  }
  listeners.forEach((changed) => changed());
}
