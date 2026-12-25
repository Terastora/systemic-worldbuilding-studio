import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { lookAtDate } from "./api";
import type { DateLook } from "./bindings/DateLook";
import type { DatePlace } from "./bindings/DatePlace";
import { T } from "./texts";

/** Whose dates are typed; an empty id: a date to look at the world at, which nobody keeps. `loads` counts how often they came from the core: each time a date can count in another way. */
export type DatesOf = Pick<DatePlace, "timeline" | "id" | "relationship"> & { loads: number };

const PAUSE = 250;
/** Before a screen reader hears it: not in the middle of a word. */
const QUIET = 900;

type Props = {
  of: DatesOf;
  field?: string;
  end: "from" | "to";
  value: string;
  onChange: (text: string) => void;
  /** Reads the same words again, for a date that still counts as it did before. */
  onAnew: () => void;
  /** Fills both ends. Only while the other one is empty. */
  onBoth?: (from: string, to: string) => void;
  /** Id of a message about the date that stands elsewhere. */
  problem?: string;
  input: { id?: string; "aria-label"?: string; "aria-required"?: true; "data-first"?: true };
};

/**
 * The one box for typing a date. Under it stands how the core understands the words, before anything is saved; the
 * words stay as they are. The line has its room from the start, and what needs more lies over what follows: nothing
 * moves while typing, or when the box is left.
 */
export default function DateBox({ of, field, end, value, onChange, onAnew, onBoth, problem, input }: Props) {
  const [text, setText] = useState(value);
  // Undo changes the date from outside; while typing, only spaces around it differ.
  useEffect(() => setText((t) => (t.trim() === value.trim() ? t : value)), [value]);
  const [on, setOn] = useState(false);
  /** Put away with Escape, until something is typed or the box is left. */
  const [away, setAway] = useState(false);
  const open = on && !away;
  const [answer, setAnswer] = useState<{ to: string; look: DateLook } | null>(null);
  const [said, setSaid] = useState("");
  const typed = useRef(false);
  const box = useRef<HTMLInputElement>(null);
  const help = useRef<HTMLDivElement>(null);
  const line = useId();
  const { timeline, id, relationship, loads } = of;

  useEffect(() => {
    if (!text.trim()) return setAnswer(null);
    let live = true;
    const timer = setTimeout(
      () => {
        lookAtDate(text, { timeline, id, relationship, field: field ?? null, end })
          // Without an answer there is nothing to say; saving doesn't wait for it.
          .catch(() => null)
          .then((look) => live && setAnswer(look && { to: text, look }));
      },
      typed.current ? PAUSE : 0,
    );
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [text, timeline, id, relationship, field, end, loads, on]);

  const look = answer?.look;
  const now = answer?.to === text;
  const offers = look && open && now ? [
    ...(look.anew ? [{ label: look.anew, press: () => (setAnswer({ to: text, look: { ...look, anew: null } }), onAnew()) }] : []),
    ...(look.lasted && onBoth ? [{ label: T.dates.lasted(...look.lasted), press: () => (setText(look.lasted![end === "from" ? 0 : 1]), onBoth(...look.lasted!)) }] : []),
    ...look.offers.map((offer) => ({ label: offer, press: () => (setText(offer), onChange(offer)) })),
  ] : [];
  const full = look?.line ? (look.read ? look.line : id ? `${look.line} ${T.dates.kept}` : look.line) : "";
  // Left, it says only what the words don't.
  const short = !look?.line ? "" : !look.read ? (look.anew ? T.dates.notYet : id ? T.dates.onlyWords : look.line) : look.line.toLowerCase() === text.trim().toLowerCase() ? "" : look.line;

  const visible = open ? full : on ? "" : short;

  const aloud = now && full ? `${full} ${offers.length ? T.dates.offers(offers.length) : ""}`.trim() : "";
  useEffect(() => {
    if (!on || !typed.current) return setSaid("");
    if (!aloud) return;
    const timer = setTimeout(() => setSaid(aloud), QUIET);
    return () => clearTimeout(timer);
  }, [on, aloud, text]);

  // In a sentence the box can stand far to the right.
  useLayoutEffect(() => {
    const el = help.current;
    const room = el?.closest(".sentence");
    if (!el || !room) return;
    el.style.left = "0px";
    const all = room.getBoundingClientRect();
    el.style.maxWidth = open ? `min(20rem, ${all.width - 16}px)` : "";
    const mine = el.getBoundingClientRect();
    el.style.left = `${Math.max(Math.min(0, all.right - mine.right - 8), all.left - mine.left + 8)}px`;
  });

  const refused = !!look && now && !look.read && !!look.line;
  // At the lower edge of the window it would lie below it. Only when there is more to see, not at every key.
  useEffect(() => {
    if (open && full) help.current?.scrollIntoView?.({ block: "nearest" });
  }, [open && !!full, refused, offers.length > 0]);
  return (
    <div
      className={open ? "date-box on" : "date-box"}
      onFocus={() => setOn(true)}
      onBlur={(e) => {
        if (e.currentTarget.contains(e.relatedTarget)) return;
        setOn(false);
        setAway(false);
        typed.current = false;
      }}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || !open || !full) return;
        // Only this; the next one closes what is around the box.
        e.stopPropagation();
        box.current?.focus();
        setAway(true);
      }}
    >
      <input
        {...input}
        ref={box}
        autoComplete="off"
        aria-invalid={refused || !!problem || undefined}
        aria-describedby={[full && line, problem].filter(Boolean).join(" ") || undefined}
        placeholder={T.dates.example}
        value={text}
        onChange={(e) => {
          typed.current = true;
          setAway(false);
          setText(e.target.value);
          onChange(e.target.value);
        }}
      />
      <div className="date-room">
        {visible && (
          // Pressing an offer must not take the focus out of the box first.
          <div ref={help} className={`date-help${refused ? " unread" : ""}${now ? "" : " waiting"}`} onMouseDown={(e) => e.preventDefault()}>
            <p aria-hidden="true">{visible}</p>
            {offers.length > 0 && (
              <div className="date-offers" role="group" aria-label={T.dates.instead}>
                {offers.map((o) => (
                  <button
                    key={o.label}
                    type="button"
                    onClick={() => {
                      typed.current = true;
                      box.current?.focus();
                      o.press();
                    }}
                  >
                    {o.label}
                  </button>
                ))}
              </div>
            )}
          </div>
        )}
      </div>
      <span id={line} hidden>{full}</span>
      <span className="sr-only" aria-live="polite">{said}</span>
    </div>
  );
}
