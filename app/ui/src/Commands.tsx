import { SquareChevronRight } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { keepFocus, useDialogFocus } from "./dialog";
import { COMMANDS, type CommandId, keysOf, refusal, setShortcut, useShortcuts } from "./shortcuts";
import { T } from "./texts";

/** Something that can be done now; `id` if it can have a shortcut. */
export type Command = { id?: CommandId; label: string; icon: ReactNode; hint?: string; run: () => void };
/** What the list says when it offers something other than commands. */
export type PaletteWords = { title: string; find: string; count: (n: number) => string; run: string };

/** All commands (#14): type to narrow, Enter to run. */
export function Palette({ commands, onClose, words: own }: { commands: Command[]; onClose: () => void; words?: PaletteWords }) {
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  const keys = useShortcuts();
  const input = useRef<HTMLInputElement>(null);
  useDialogFocus(input);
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
      <div className="search-dialog palette" tabIndex={-1} role="dialog" aria-modal="true" aria-label={own?.title ?? T.commands.all}>
        <label className="search-line">
          <SquareChevronRight size={20} aria-hidden="true" />
          <input
            ref={input}
            role="combobox"
            aria-label={own?.find ?? T.commands.find}
            aria-expanded={shown.length > 0}
            aria-controls="commands"
            aria-activedescendant={shown.length ? `command-${at}` : undefined}
            autoComplete="off"
            placeholder={own?.title ?? T.commands.ask}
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
        <ul id="commands" role="listbox" aria-label={own?.title ?? T.commands.commands} className="search-hits">
          {shown.map((c, i) => (
            <li key={i} id={`command-${i}`} role="option" aria-selected={i === at} onMouseMove={(e) => (e.movementX || e.movementY) && setAt(i)} onClick={() => run(c)}>
              {c.icon} <span className="grow">{c.label}</span>
              {c.hint && <small>{c.hint}</small>}
              {c.id && keys[c.id] && <kbd>{keys[c.id]}</kbd>}
            </li>
          ))}
        </ul>
        <p className="search-foot" role="status">
          {(own?.count ?? T.commands.count)(shown.length)}
          <span aria-hidden="true"><kbd>↑</kbd><kbd>↓</kbd> {T.commands.choose} <kbd>{T.common.enterKey}</kbd> {own?.run ?? T.commands.run} <kbd>{T.common.escKey}</kbd> {T.commands.close}</span>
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
  useDialogFocus(box);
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
    setMessage(remove ? T.commands.removed(T.commands.names[id]) : T.commands.changed(T.commands.names[id], pressed));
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
      <div ref={box} className="dialog shortcuts" tabIndex={-1} role="dialog" aria-modal="true" aria-label={T.commands.shortcuts}>
        <h2>{T.commands.shortcuts}</h2>
        <p className="muted">{T.commands.shortcutsHow}</p>
        <ul>
          {ids.map((id) => (
            <li key={id}>
              <span className="grow">{T.commands.names[id]}</span>
              <button
                type="button"
                aria-label={T.commands.withKeys(T.commands.names[id], changing === id ? T.commands.pressKeys : keys[id] || T.commands.none)}
                aria-pressed={changing === id}
                onClick={(e) => {
                  e.currentTarget.focus(); // WebKit doesn't by itself
                  setChanging(id);
                  setMessage("");
                }}
                onBlur={() => setChanging((c) => (c === id ? null : c))}
                onKeyDown={(e) => press(e, id)}
              >
                {changing === id ? T.commands.pressKeys : keys[id] ? <kbd>{keys[id]}</kbd> : T.commands.none}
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
              setMessage(T.commands.reset);
            }}
          >
            {T.commands.resetAll}
          </button>
          <button type="button" className="primary" onClick={onClose}>{T.common.done}</button>
        </div>
      </div>
    </div>
  );
}
