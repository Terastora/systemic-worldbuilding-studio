import { BookOpen, ListTree } from "lucide-react";
import { type ComponentProps, useState } from "react";
import { EntryBox } from "./EntryEditor";
import { T } from "./texts";

/** How an entry is shown: with its text, or with its facts in the middle. One choice for all, kept on this computer. */
export type EntryView = "article" | "facts";
const STORE = "sws.view";
export function useEntryView() {
  const [view, set] = useState<EntryView>(() => (localStorage.getItem(STORE) === "facts" ? "facts" : "article"));
  return [view, (to: EntryView) => (localStorage.setItem(STORE, to), set(to))] as const;
}

export const ViewSwitch = ({ view, onView }: { view: EntryView; onView: (v: EntryView) => void }) => (
  <span className="switch" role="group" aria-label={T.views.view}>
    {([["article", BookOpen, T.views.article], ["facts", ListTree, T.views.facts]] as const).map(([v, Icon, label]) => (
      <button key={v} type="button" aria-pressed={view === v} onClick={() => onView(v)}>
        <Icon size={14} aria-hidden="true" /> {label}
      </button>
    ))}
  </span>
);

/** The entry's facts at the page's width: the same fact box the panel has beside the article. */
export const Facts = (props: ComponentProps<typeof EntryBox>) => (
  <section className="facts-sheet" aria-label={T.views.facts} data-part>
    <h2>{T.views.facts}</h2>
    <EntryBox {...props} all none={<p className="muted">{T.views.noFacts}</p>} />
  </section>
);
