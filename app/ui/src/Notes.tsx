import { Lock } from "lucide-react";
import type { Editor } from "./EntryEditor";
import { T } from "./texts";

/** Marks one of the two parts for the right-click menu. */
export const WRITTEN = "written:";
export type Written = "sources" | "notes";
/** The box of a part, for whatever leads there. */
export const boxOf = (part: Written) => `entry-${part}`;

const lines = (text: string) => text.split("\n").filter((s) => s.trim());
/** Where the web view can't fit a box to its text (`field-sizing`). */
const rowsOf = (text: string) => Math.min(text.split("\n").length + 1, 20);

/** Where the entry's facts come from: one source to a line (#19). */
export function Sources({ ed }: { ed: Editor }) {
  const { sources } = ed.draft!;
  const all = lines(sources);
  if (!ed.editing && !all.length) return null;
  return (
    <section className="kept sources" aria-label={T.sources.heading} data-part data-picture={`${WRITTEN}sources`} data-name={T.sources.heading} data-bare>
      <h2>{T.sources.heading}</h2>
      {ed.editing ? (
        <textarea
          id={boxOf("sources")}
          className="edit"
          aria-label={T.sources.heading}
          placeholder={T.sources.ask}
          rows={rowsOf(sources)}
          value={sources}
          onChange={(x) => ed.change({ sources: x.target.value }, { sources: x.target.value })}
          onBlur={() => void ed.flush()}
        />
      ) : (
        <ol>
          {all.map((s, i) => (
            // Reachable by keyboard, for its menu.
            <li key={i} tabIndex={0} data-picture={`${WRITTEN}sources`} data-name={s.trim()} data-bare>
              {s}
            </li>
          ))}
        </ol>
      )}
    </section>
  );
}

/** What the author notes for themselves. Nothing made for readers may ever have it (#19). */
export function Notes({ ed }: { ed: Editor }) {
  const { author_notes: notes } = ed.draft!;
  if (!ed.editing && !notes.trim()) return null;
  return (
    <section className="kept notes" aria-label={T.notes.heading} data-part data-picture={`${WRITTEN}notes`} data-name={T.notes.heading} data-bare>
      <header>
        <h2>
          <Lock size={14} aria-hidden="true" /> {T.notes.heading}
        </h2>
        <small id="entry-notes-how">{T.notes.how}</small>
      </header>
      {ed.editing ? (
        <textarea
          id={boxOf("notes")}
          className="edit"
          aria-label={T.notes.heading}
          aria-describedby="entry-notes-how"
          placeholder={T.notes.ask}
          rows={rowsOf(notes)}
          value={notes}
          onChange={(x) => ed.change({ author_notes: x.target.value }, { author_notes: x.target.value })}
          onBlur={() => void ed.flush()}
        />
      ) : (
        <p tabIndex={0}>{notes}</p>
      )}
    </section>
  );
}
