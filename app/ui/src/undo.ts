import { useRef } from "react";
import { type Entry, entryHistory, type Revision, restoreRevision, type SavedEntry } from "./api";

/** The saves as they were at the first undo, newest first, and which of them the entry is at. */
type Trail = { key: string; steps: Revision[]; at: number; head: number | undefined };

/**
 * Undo and redo of saved changes (#14): each puts back the save before or after, as a new change. The place in
 * the history is remembered until the entry changes in another way.
 */
export function useUndo() {
  const trail = useRef<Trail | null>(null);
  const last = useRef<Promise<unknown>>(Promise.resolve());
  const step = async (timeline: string, entry: Entry, by: 1 | -1): Promise<{ saved: SavedEntry; changes: string[] } | null> => {
    const key = `${timeline}|${entry.id}`;
    const list = await entryHistory(timeline, entry.id);
    let t = trail.current;
    if (!t || t.key !== key || t.head !== list[0]?.seq) t = { key, steps: list, at: 0, head: list[0]?.seq };
    const to = t.at + by;
    if (to < 0 || to >= t.steps.length) return null;
    const saved = await restoreRevision(timeline, entry.id, t.steps[to].seq, true);
    const head = (await entryHistory(timeline, entry.id))[0]?.seq;
    trail.current = { ...t, at: to, head };
    return { saved, changes: t.steps[by > 0 ? t.at : to].changes };
  };
  /** `by`: 1 undoes, -1 redoes; one after another. Answers null when there is nothing to do. */
  return (...args: Parameters<typeof step>) => {
    const next = last.current.then(() => step(...args));
    last.current = next.catch(() => {});
    return next;
  };
}
