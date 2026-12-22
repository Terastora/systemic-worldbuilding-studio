import { useRef } from "react";
import { type Entry, entryHistory, type Revision, restoreRevision, type SavedEntry } from "./api";

/** The saves as they were at the first undo, newest first, and which of them the entry is at. */
type Trail = { steps: Revision[]; at: number; head: number | undefined };
/** The history lists changes closer together than this (ms) as one save (ONE_SAVE in history.rs), with some room. */
const ONE_SAVE = 550;

/**
 * Undo and redo of saved changes (#14): each puts back the save before or after, as a new change. The place in
 * each entry's history is remembered until that entry changes in another way.
 */
export function useUndo() {
  const trails = useRef(new Map<string, Trail>());
  const last = useRef<Promise<unknown>>(Promise.resolve());
  const step = async (timeline: string, entry: Entry, by: 1 | -1): Promise<{ saved: SavedEntry; changes: string[] } | null> => {
    const key = `${timeline}|${entry.id}`;
    const list = await entryHistory(timeline, entry.id);
    let t = trails.current.get(key);
    if (!t || t.head !== list[0]?.seq) {
      t = { steps: list, at: 0, head: list[0]?.seq };
      // Right after a save, the undo would count as part of it, and what is undone would never be listed.
      const wait = Math.min(ONE_SAVE, Date.parse(list[0]?.changed_at) + ONE_SAVE - Date.now());
      if (wait > 0) await new Promise((r) => setTimeout(r, wait));
    }
    const to = t.at + by;
    // Keeping less history may have deleted the step.
    if (!list.some((r) => r.seq === t.steps[to]?.seq)) return null;
    const saved = await restoreRevision(timeline, entry.id, t.steps[to].seq, true);
    const head = (await entryHistory(timeline, entry.id))[0]?.seq;
    trails.current.set(key, { ...t, at: to, head });
    // A save that only followed a change to the type has nothing to take back: go on to the next.
    if (JSON.stringify(saved.entry) === JSON.stringify(entry)) return step(timeline, entry, by);
    return { saved, changes: t.steps[by > 0 ? t.at : to].changes };
  };
  /** `by`: 1 undoes, -1 redoes; one after another. Answers null when there is nothing to do. */
  return (...args: Parameters<typeof step>) => {
    const next = last.current.then(() => step(...args));
    last.current = next.catch(() => {});
    return next;
  };
}
