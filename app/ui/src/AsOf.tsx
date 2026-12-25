import { ChevronLeft, ChevronRight, Clock, Pencil } from "lucide-react";
import { useRef, useState, useSyncExternalStore } from "react";
import { asOf, errorMessage, type ViewAt } from "./api";
import DateBox from "./DateBox";
import { keepFocus, useDialogFocus } from "./dialog";
import { T } from "./texts";

/** The date the world is looked at, or null for all of time (#26). */
export const useAsOf = () => useSyncExternalStore(asOf.subscribe, asOf.now);

/** What an action is called that can only be done after leaving the date. */
export const leaving = (action: string) => {
  const view = asOf.now();
  return view ? T.asOf.leaves(action, view.short) : action;
};

/** On what may have held at the date, or not. */
export const Perhaps = ({ words = "" }: { words?: string }) => (
  <>
    {" "}
    <small className="perhaps">
      <span className="hollow" aria-hidden="true" />
      {T.asOf.perhapsWhen(words)}
    </small>
  </>
);

/** For what still shows all of time: it must not pass for the date's. */
export const AllOfTime = () => (useAsOf() ? <p className="all-of-time">{T.asOf.allOfTime}</p> : null);

/** On every page while the world is looked at as of a date. */
export function Band({ onStep, onAsk, onBack }: { onStep: (at: ViewAt) => void; onAsk: () => void; onBack: () => void }) {
  const view = useAsOf();
  if (!view) return null;
  const { before, after } = view;
  return (
    <div className="band" role="region" aria-label={T.asOf.band}>
      <Clock size={17} aria-hidden="true" />
      <strong title={T.asOf.world(view.words)}><span className="wide">{T.asOf.world("")}</span>{view.words}</strong>
      {before && (
        <button type="button" aria-label={T.asOf.year(before.short)} onClick={() => onStep(before.at)}>
          <ChevronLeft size={14} aria-hidden="true" /><span className="year">{before.short}</span>
        </button>
      )}
      {after && (
        <button type="button" aria-label={T.asOf.year(after.short)} onClick={() => onStep(after.at)}>
          <span className="year">{after.short}</span><ChevronRight size={14} aria-hidden="true" />
        </button>
      )}
      <button type="button" aria-label={T.asOf.other} title={T.asOf.other} onClick={onAsk}>
        <Pencil size={13} aria-hidden="true" /><span className="wide">{T.asOf.other}</span>
      </button>
      <span className="spacer" />
      <button type="button" className="all" aria-label={T.asOf.back} onClick={onBack}>
        {T.asOf.backShort}<span className="year">{T.asOf.backRest}</span>
      </button>
    </div>
  );
}

/** Asks for the date. `onLook` fails if it isn't one. */
export function AskDate({ timeline, onLook, onClose }: { timeline: string; onLook: (at: ViewAt) => Promise<void>; onClose: () => void }) {
  const [text, setText] = useState(asOf.now()?.at.entered ?? "");
  const [error, setError] = useState("");
  const box = useRef<HTMLFormElement>(null);
  useDialogFocus({ get current() { return box.current?.querySelector("input") ?? null; } });
  const calendar = asOf.now()?.at.entered === text ? (asOf.now()?.at.calendar ?? null) : null;
  return (
    <div
      className="dialog-backdrop"
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
      onKeyDown={(e) => {
        if (e.key === "Escape") onClose();
        keepFocus(e);
      }}
    >
      <form
        ref={box}
        className="dialog as-of"
        role="dialog"
        aria-modal="true"
        aria-label={T.asOf.see}
        onSubmit={(e) => {
          e.preventDefault();
          if (text.trim()) onLook({ calendar, entered: text.trim() }).then(onClose, (err) => setError(errorMessage(err)));
        }}
      >
        <h2>{T.asOf.see}</h2>
        <p className="muted">{T.asOf.how}</p>
        <DateBox of={{ timeline, id: "", relationship: false, loads: 0 }} end="from" value={text} onChange={(t) => (setText(t), setError(""))} onAnew={() => {}} input={{ "aria-label": T.asOf.ask }} />
        {error && <p role="alert" className="field-problem">{error}</p>}
        <div className="row">
          <button type="button" className="ghost" onClick={onClose}>{T.common.cancel}</button>
          <button type="submit" className="primary" aria-disabled={!text.trim()}>{T.asOf.show}</button>
        </div>
      </form>
    </div>
  );
}
