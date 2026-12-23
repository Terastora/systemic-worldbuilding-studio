import { ArrowLeft, ArrowRight, Download, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { keepFocus, useDialogFocus } from "./dialog";
import { decoded, watchPixels } from "./Print";
import { T } from "./texts";

type Shown = { sha256: string; name: string; caption: string };

/** One picture over the whole window; the arrow keys go to the next. `mark` is its owner for the right-click menu, `said` what was just done with one. */
export default function Viewer({ pictures, start, mark, onCopy, said, onClose }: { pictures: Shown[]; start: string; mark: (p: Shown) => string; onCopy?: (sha: string) => void; said?: string; onClose: () => void }) {
  const [sha, setSha] = useState(start);
  const [state, setState] = useState<"loading" | "shown" | "bad">("loading");
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const before = useRef(0);
  /** Whether the press now under way began beside the picture, with no menu open: a click beside a menu only closes that. */
  const beside = useRef(false);
  // One that was removed meanwhile gives its place to the next.
  const found = pictures.findIndex((p) => p.sha256 === sha);
  const at = found < 0 ? Math.min(before.current, pictures.length - 1) : found;
  before.current = at;
  const now = pictures[at] as Shown | undefined;
  useDialogFocus(box);
  useEffect(() => {
    if (!now) return onClose();
    setState("loading");
    if (typeof ResizeObserver === "undefined") return; // The test browser has no layout to draw for.
    /** Counts drawings: only the latest is still wanted. */
    let turn = 0;
    let settle: ReturnType<typeof setTimeout>;
    const c = canvas.current!;
    const draw = (w: number, h: number) => {
      const mine = ++turn;
      decoded(
        now.sha256,
        () => mine === turn,
        (image) => {
          // One pixel of the picture is never more than one of the screen.
          const scale = Math.min(1, w / image.width, h / image.height);
          return [Math.max(1, Math.round(image.width * scale)), Math.max(1, Math.round(image.height * scale))];
        },
        (image) => {
          c.width = image.width;
          c.height = image.height;
          c.style.width = `${image.width / (window.devicePixelRatio || 1)}px`;
          c.getContext("2d")!.drawImage(image, 0, 0);
          setState("shown");
        },
        true,
      ).catch(() => mine === turn && setState("bad"));
    };
    const unwatch = watchPixels(c.parentElement!, (w, h) => {
      clearTimeout(settle);
      settle = setTimeout(draw, turn ? 100 : 0, w, h);
    });
    return () => {
      turn = -1;
      unwatch();
      clearTimeout(settle);
    };
  }, [now?.sha256]);
  if (!now) return null;
  const go = (to: number) => pictures[to] && setSha(pictures[to].sha256);
  const name = now.caption || now.name;
  return createPortal(
    <div
      ref={box}
      className="viewer dialog-backdrop"
      tabIndex={-1}
      role="dialog"
      aria-modal="true"
      aria-label={name}
      data-picture={mark(now)}
      data-name={name}
      data-bare
      onKeyDown={(e) => {
        const to = { ArrowLeft: at - 1, ArrowRight: at + 1, Home: 0, End: pictures.length - 1 }[e.key];
        if (e.key === "Escape") onClose();
        else if (to !== undefined && !e.ctrlKey && !e.altKey) {
          e.preventDefault();
          go(to);
        }
        keepFocus(e);
      }}
    >
      <div
        className="viewer-picture"
        onMouseDown={(e) => {
          beside.current = e.target === e.currentTarget && !document.querySelector("[role=menu]");
        }}
        onClick={(e) => beside.current && e.target === e.currentTarget && onClose()}
      >
        <canvas ref={canvas} hidden={state !== "shown"} aria-hidden="true" />
        {state !== "shown" && <p role={state === "bad" ? "alert" : "status"}>{state === "bad" ? T.files.cannotShow : T.common.loading}</p>}
      </div>
      <p aria-live="polite" className="sr-only">{said}</p>
      <footer>
        {pictures.length > 1 && (
          <>
            <button type="button" className="ghost icon" aria-label={T.files.previous} title={T.files.previous} aria-disabled={at === 0} onClick={() => go(at - 1)}>
              <ArrowLeft size={18} aria-hidden="true" />
            </button>
            <button type="button" className="ghost icon" aria-label={T.files.next} title={T.files.next} aria-disabled={at === pictures.length - 1} onClick={() => go(at + 1)}>
              <ArrowRight size={18} aria-hidden="true" />
            </button>
          </>
        )}
        <p aria-live="polite">
          <span>{name}</span> {pictures.length > 1 && <small>{T.files.of(at + 1, pictures.length)}</small>}
        </p>
        {onCopy && (
          <button type="button" className="ghost" onClick={() => onCopy(now.sha256)}>
            <Download size={14} aria-hidden="true" /> <span className="label">{T.files.saveCopy}</span>
          </button>
        )}
        <button type="button" className="ghost icon" aria-label={T.common.close} title={T.history.closeHow} onClick={onClose}>
          <X size={18} aria-hidden="true" />
        </button>
      </footer>
    </div>,
    document.body,
  );
}
