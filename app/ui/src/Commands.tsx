import { SquareChevronRight } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { keepFocus } from "./dialog";
import { COMMANDS, type CommandId, keysOf, refusal, setShortcut, useShortcuts } from "./shortcuts";

/** Something that can be done now; `id` if it can have a shortcut. */
export type Command = { id?: CommandId; label: string; icon: ReactNode; run: () => void };

/** The page behind a dialog gets the focus back when it closes. */
function useReturnFocus() {
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    return () => before?.focus();
  }, []);
}

/** All commands (#14): type to narrow, Enter to run. */
export function Palette({ commands, onClose }: { commands: Command[]; onClose: () => void }) {
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  const keys = useShortcuts();
  const input = useRef<HTMLInputElement>(null);
  useReturnFocus();
  useEffect(() => input.current?.focus(), []);
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  const shown = commands.filter((c) => words.every((w) => c.label.toLowerCase().includes(w)));
  useEffect(() => {
    document.getElementById(`command-${at}`)?.scrollIntoView?.({ block: "nearest" });
  }, [at]);
  const run = (command: Command) => {
    onClose();
    // After the focus has gone back: a command may move it itself.
    setTimeout(command.run);
  };
  return (
    <div
      className="dialog-backdrop search-backdrop"
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
      onKeyDown={(e) => {
        if (e.key === "Escape") onClose();
        keepFocus(e);
      }}
    >
      <div className="search-dialog palette" tabIndex={-1} role="dialog" aria-modal="true" aria-label="All commands">
        <label className="search-line">
          <SquareChevronRight size={20} aria-hidden="true" />
          <input
            ref={input}
            role="combobox"
            aria-label="Find a command"
            aria-expanded={shown.length > 0}
            aria-controls="commands"
            aria-activedescendant={shown.length ? `command-${at}` : undefined}
            autoComplete="off"
            placeholder="What do you want to do?"
            value={text}
            onChange={(e) => {
              setText(e.target.value);
              setAt(0);
            }}
            onKeyDown={(e) => {
              const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
              if (step && shown.length) {
                e.preventDefault();
                setAt((at + step + shown.length) % shown.length);
              }
              if (e.key === "Enter" && !e.nativeEvent.isComposing && shown[at]) run(shown[at]);
            }}
          />
        </label>
        <ul id="commands" role="listbox" aria-label="Commands" className="search-hits">
          {shown.map((c, i) => (
            <li key={i} id={`command-${i}`} role="option" aria-selected={i === at} onMouseMove={(e) => (e.movementX || e.movementY) && setAt(i)} onClick={() => run(c)}>
              {c.icon} <span className="grow">{c.label}</span>
              {c.id && keys[c.id] && <kbd>{keys[c.id]}</kbd>}
            </li>
          ))}
        </ul>
        <p className="search-foot" role="status">
          {shown.length ? `${shown.length} ${shown.length === 1 ? "command" : "commands"}` : "No command is called that."}
          <span aria-hidden="true"><kbd>↑</kbd><kbd>↓</kbd> choose <kbd>Enter</kbd> run <kbd>Esc</kbd> close</span>
        </p>
      </div>
    </div>
  );
}

/** Every shortcut, changed by pressing the new keys. */
export function ShortcutsDialog({ onClose }: { onClose: () => void }) {
  const keys = useShortcuts();
  const [changing, setChanging] = useState<CommandId | null>(null);
  const [message, setMessage] = useState("");
  const box = useRef<HTMLDivElement>(null);
  useReturnFocus();
  useEffect(() => box.current?.focus(), []);
  const ids = Object.keys(COMMANDS) as CommandId[];
  const press = (e: React.KeyboardEvent, id: CommandId) => {
    if (changing !== id || e.key === "Tab") return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") return setChanging(null);
    const pressed = keysOf(e);
    if (!pressed) return;
    const remove = pressed === "Backspace" || pressed === "Delete";
    const no = remove ? null : refusal(pressed, id, keys);
    if (no) return setMessage(no);
    setShortcut(id, remove ? "" : pressed);
    setMessage(remove ? `"${COMMANDS[id][0]}" has no shortcut now.` : `"${COMMANDS[id][0]}" is now ${pressed}.`);
    setChanging(null);
  };
  return (
    <div
      className="dialog-backdrop"
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
      onKeyDown={(e) => {
        if (e.key === "Escape") onClose();
        keepFocus(e);
      }}
    >
      <div ref={box} className="dialog shortcuts" tabIndex={-1} role="dialog" aria-modal="true" aria-label="Keyboard shortcuts">
        <h2>Keyboard shortcuts</h2>
        <p className="muted">Choose one, then press the new keys. Backspace leaves it without.</p>
        <ul>
          {ids.map((id) => (
            <li key={id}>
              <span className="grow">{COMMANDS[id][0]}</span>
              <button
                type="button"
                aria-label={`${COMMANDS[id][0]}: ${changing === id ? "press the new keys" : keys[id] || "no shortcut"}`}
                aria-pressed={changing === id}
                onClick={(e) => {
                  e.currentTarget.focus(); // WebKit doesn't by itself
                  setChanging(id);
                  setMessage("");
                }}
                onBlur={() => setChanging((c) => (c === id ? null : c))}
                onKeyDown={(e) => press(e, id)}
              >
                {changing === id ? "Press keys…" : keys[id] ? <kbd>{keys[id]}</kbd> : "None"}
              </button>
            </li>
          ))}
        </ul>
        <p role="status" className="shortcut-message">{message}</p>
        <div className="row">
          <button
            type="button"
            className="ghost"
            onClick={() => {
              setShortcut();
              setMessage("Every shortcut is as it was at first.");
            }}
          >
            Reset all
          </button>
          <button type="button" className="primary" onClick={onClose}>Done</button>
        </div>
      </div>
    </div>
  );
}
