import { Maximize, Minus, Plus, RotateCcw } from "lucide-react";
import { type KeyboardEvent, type RefObject, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { assetData, type Framing, pictureData } from "./api";
import { keepFocus, useDialogFocus } from "./dialog";
import { blank, decoded, drawnMap, type Framed, framedAs, type How, LARGEST, melt, MOST_ENLARGED, moved, place, resized, smallest, watchPixels } from "./drawing";
import { type Frame, framedIn } from "./pictures";
import { shapeOf } from "./FactBox";
import { T } from "./texts";
import { useTheme } from "./theme";

type Map = { seed: string; zoom: number; /** What a panel covers at the right, in pixels of the page; see `place`. */ beside?: number };
/** A frame in the screen's own pixels, and their number to one of the page. */
type Pixels = { w: number; h: number; ratio: number };
type Move = (change: (now: Framed, image: ImageBitmap, w: number, h: number, ratio: number) => Framed) => void;

/** The picture of an owner, or the stored one `sha`, decoded once for the whole time it is being placed. */
function useImage(owner: string | undefined, sha?: string): ImageBitmap | "bad" | null {
  const [image, setImage] = useState<ImageBitmap | "bad" | null>(null);
  useEffect(() => {
    let live = true;
    let mine: ImageBitmap | undefined;
    decoded(
      () => (sha ? assetData(sha) : pictureData(owner!)),
      () => live,
      async (read) => {
        // The queue closes the one it made; this one stays.
        const copy = await createImageBitmap(read);
        if (!live) return copy.close();
        setImage((mine = copy));
      },
      true,
    ).catch(() => live && setImage("bad"));
    return () => {
      live = false;
      mine?.close();
    };
  }, [owner, sha]);
  return image;
}

/** Draws the picture at once wherever it is moved to; `Terrain` draws the final one, more finely. */
function Live({ image, how, framed, map, onSize }: { image: ImageBitmap | "bad" | null; how: How; framed?: Framed; map: Map; onSize?: (p: Pixels) => void }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [theme] = useTheme();
  const beside = map.beside ?? 0;
  const [size, setSize] = useState<Pixels | null>(null);
  useEffect(() => {
    if (typeof ResizeObserver === "undefined") return; // The test browser has no layout to draw for.
    return watchPixels(ref.current!, (w, h, ratio) => {
      if (!w || !h) return;
      setSize({ w, h, ratio });
      onSize?.({ w, h, ratio });
    });
  }, []);
  const ground = useMemo(() => size && drawnMap(map.seed, map.zoom, theme, size.w, size.h, size.ratio), [size?.w, size?.h, size?.ratio, map.seed, map.zoom, theme]);
  useLayoutEffect(() => {
    if (!size || !ground) return;
    const { w, h, ratio } = size;
    const canvas = ref.current!;
    if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
    const pen = canvas.getContext("2d")!;
    pen.drawImage(ground, 0, 0, w, h);
    const at = image && image !== "bad" && place(how, image, w, h, framed, beside * ratio);
    if (!at) return;
    const over = blank(w, h);
    const on = over.getContext("2d")!;
    on.imageSmoothingQuality = "high";
    on.drawImage(image as ImageBitmap, ...at);
    if (framed || how === "header") melt(on, at, w, h);
    pen.drawImage(over, 0, 0);
  }, [size, ground, image, how, framed, beside]);
  return <canvas ref={ref} className="terrain" aria-hidden="true" />;
}

/** Dragging, pinching, the wheel and two fingers on a touchpad, all on `surface`. */
function useGestures(surface: RefObject<HTMLElement | null>, move: Move) {
  const run = useRef(move);
  run.current = move;
  useEffect(() => {
    const el = surface.current!;
    const down = new Map<number, [number, number]>();
    const at = (e: { clientX: number; clientY: number }): [number, number] => {
      const r = el.getBoundingClientRect();
      return [e.clientX - r.left, e.clientY - r.top];
    };
    const size = (factor: number, [x, y]: [number, number]) =>
      run.current((f, image, w, h, ratio) => resized(f, image, w, h, f[2] * factor, [x * ratio, y * ratio]));
    const by = (dx: number, dy: number) => run.current((f, image, w, h, ratio) => moved(f, image, w, h, dx * ratio, dy * ratio));
    const press = (e: PointerEvent) => {
      if (e.button) return;
      down.set(e.pointerId, at(e));
      el.setPointerCapture?.(e.pointerId);
    };
    const drag = (e: PointerEvent) => {
      const was = down.get(e.pointerId);
      if (!was) return;
      const now = at(e);
      const other = [...down].find(([id]) => id !== e.pointerId)?.[1];
      down.set(e.pointerId, now);
      const half = other ? 2 : 1; // Of two fingers each moves the picture half the way.
      by((now[0] - was[0]) / half, (now[1] - was[1]) / half);
      if (!other) return;
      const apart = (p: number[]) => Math.max(1, Math.hypot(p[0] - other[0], p[1] - other[1]));
      size(apart(now) / apart(was), [(now[0] + other[0]) / 2, (now[1] + other[1]) / 2]);
    };
    const lift = (e: PointerEvent) => void down.delete(e.pointerId);
    let last = -Infinity;
    let fingers = false;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      // A mouse turns in whole notches, straight up or down; two fingers on a touchpad give small steps, any way. Asked
      // anew after a pause, so that one step in the middle that looks like the other doesn't count.
      if (e.timeStamp - last > 250) fingers = false;
      last = e.timeStamp;
      const notch = (e as WheelEvent & { wheelDeltaY?: number }).wheelDeltaY;
      if (e.deltaX || (!e.deltaMode && notch !== undefined && notch % 120 !== 0)) fingers = true;
      // Pinching on a touchpad comes as a wheel with Ctrl.
      if (e.ctrlKey) size(Math.exp(-e.deltaY / (Math.abs(e.deltaY) < 50 ? 100 : 700)), at(e));
      else if (fingers) by(-e.deltaX, -e.deltaY);
      else size(e.deltaY < 0 ? 1.1 : 1 / 1.1, at(e));
    };
    el.addEventListener("pointerdown", press);
    el.addEventListener("pointermove", drag);
    el.addEventListener("pointerup", lift);
    el.addEventListener("pointercancel", lift);
    el.addEventListener("wheel", wheel, { passive: false });
    return () => {
      el.removeEventListener("pointerdown", press);
      el.removeEventListener("pointermove", drag);
      el.removeEventListener("pointerup", lift);
      el.removeEventListener("pointercancel", lift);
      el.removeEventListener("wheel", wheel);
    };
  }, []);
}

const ARROWS: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
/** The arrow keys, in larger steps with Shift, and + and −. False for any other key, and on the slider, which has its own. */
function keyed(e: KeyboardEvent, move: Move): boolean {
  if (e.ctrlKey || e.altKey || e.metaKey) return false;
  const to = ARROWS[e.key];
  if (to && !(e.target as Element).matches("input")) {
    const step = e.shiftKey ? 40 : 8;
    move((f, image, w, h, ratio) => moved(f, image, w, h, to[0] * step * ratio, to[1] * step * ratio));
  } else if ("+=-_−".includes(e.key)) {
    move((f, image, w, h) => resized(f, image, w, h, f[2] * ("+=".includes(e.key) ? 1.1 : 1 / 1.1)));
  } else return false;
  e.preventDefault();
  return true;
}

/** How far a picture is placed, and the lines and buttons for it that both ways of adjusting share. */
function Controls({ how, image, framed, px, beside = 0, less = 1, move, onReset, saving, problem, onCancel, onSave }: {
  how: How; image: ImageBitmap | "bad" | null; framed?: Framed; px: Pixels | null; beside?: number; /** How much smaller it is really shown than here. */ less?: number; move: Move; onReset: () => void; saving: boolean; problem: string | null; onCancel: () => void; onSave: () => void;
}) {
  const ready = image && image !== "bad" && px ? { image, ...px } : null;
  const now = ready && (framed ?? framedAs(how, ready.image, ready.w, ready.h, beside * ready.ratio));
  const least = ready ? smallest(ready.image, ready.w, ready.h) : 0.25;
  const size = now?.[2] ?? 1;
  const shown = ready && place(how, ready.image, ready.w, ready.h, framed, beside * ready.ratio);
  const times = ready && shown ? (shown[2] / ready.image.width) * less : 0;
  const line = image === "bad" ? T.files.cannotShow : !ready ? T.adjust.loading : !shown ? T.adjust.tooLow : times > MOST_ENLARGED ? T.adjust.soft(times) : T.adjust.sharp;
  // Told once the hand rests: every step on the way would be read out.
  const stands = now ? T.adjust.stands(now) : "";
  const [said, setSaid] = useState("");
  useEffect(() => {
    const timer = setTimeout(() => setSaid(stands), 500);
    return () => clearTimeout(timer);
  }, [stands]);
  const by = (factor: number) => () => move((f, i, w, h) => resized(f, i, w, h, f[2] * factor));
  return (
    <>
      <div className="adjust-size">
        <button type="button" className="ghost icon" aria-label={T.adjust.smaller} title={T.adjust.smaller} onClick={by(1 / 1.1)}>
          <Minus size={15} aria-hidden="true" />
        </button>
        <input
          type="range"
          min={0}
          max={1}
          step={0.005}
          aria-label={T.adjust.size}
          aria-valuetext={T.adjust.percent(size)}
          value={Math.log(size / least) / Math.log(LARGEST / least)}
          onChange={(e) => {
            const to = least * (LARGEST / least) ** Number(e.target.value);
            move((f, i, w, h) => resized(f, i, w, h, to));
          }}
        />
        <button type="button" className="ghost icon" aria-label={T.adjust.larger} title={T.adjust.larger} onClick={by(1.1)}>
          <Plus size={15} aria-hidden="true" />
        </button>
        <output>{T.adjust.percent(size)}</output>
      </div>
      <p className="adjust-line" role="status">{line}</p>
      <p className="sr-only" aria-live="polite">{said}</p>
      {problem && <p className="error" role="alert">{problem}</p>}
      <div className="adjust-buttons">
        <button type="button" className="ghost" title={T.adjust.fillHow} onClick={() => move((f, i, w, h) => resized(f, i, w, h, 1))}>
          <Maximize size={14} aria-hidden="true" /> {T.adjust.fill}
        </button>
        <button type="button" className="ghost" title={T.adjust.againHow} onClick={onReset}>
          <RotateCcw size={14} aria-hidden="true" /> {T.adjust.again}
        </button>
        <span className="spacer" />
        <button type="button" className="ghost" onClick={onCancel}>
          {T.common.cancel}
        </button>
        <button type="button" className="primary" aria-disabled={saving || !ready} onClick={() => !saving && ready && onSave()}>
          {T.adjust.save}
        </button>
      </div>
    </>
  );
}

const exact = (f: Framed): Framed => f.map((n) => Math.round(n * 1e4) / 1e4) as Framed;

export type Adjusted = {
  owner: string;
  framing: Framing;
  map: Map;
  /** What is placed, in words: a page, or for whom a background is. */
  name: string;
  saving: boolean;
  problem: string | null;
  onCancel: () => void;
  onSave: (framing: Framing) => void;
};

/** The picture at the top of the page, placed where it stands: the page itself steps back. */
export function AdjustTop({ owner, framing, map, name, saving, problem, onCancel, onSave }: Adjusted) {
  const [framed, setFramed] = useState(framing.header);
  const [px, setPx] = useState<Pixels | null>(null);
  const [top, setTop] = useState({ height: 330, bar: 0 });
  const surface = useRef<HTMLDivElement>(null);
  const backdrop = document.querySelector<HTMLElement>(".backdrop");
  const image = useImage(owner);
  const move: Move = (change) => image && image !== "bad" && px && setFramed((f) => change(f ?? framedAs("header", image, px.w, px.h, (map.beside ?? 0) * px.ratio), image, px.w, px.h, px.ratio));
  useDialogFocus(surface);
  useGestures(surface, move);
  useEffect(() => {
    const page = backdrop?.parentElement;
    // Not a class: React writes those anew when the window gets narrower.
    page?.toggleAttribute("data-adjusting", true);
    // The start page scrolls with its picture.
    backdrop?.scrollIntoView?.();
    return () => page?.removeAttribute("data-adjusting");
  }, []);
  useLayoutEffect(() => {
    const bar = document.querySelector(".topbar, .start-header")?.getBoundingClientRect();
    setTop({ height: backdrop?.getBoundingClientRect().height || 330, bar: bar?.bottom ?? 0 });
  }, [px]);
  return (
    <>
      {backdrop && createPortal(<Live image={image} how="header" framed={framed} map={map} onSize={setPx} />, backdrop)}
      {createPortal(
        <div
          className="adjust-top dialog-backdrop"
          tabIndex={-1} // A click beside the controls leaves the focus here, and with it the keys.
          role="dialog"
          aria-modal="true"
          aria-label={T.adjust.topOf(name)}
          onKeyDown={(e) => {
            if (e.key === "Escape") onCancel();
            else if (!keyed(e, move)) keepFocus(e);
          }}
        >
          <div ref={surface} className="adjust-surface" style={{ height: top.height }} tabIndex={0} role="application" aria-label={T.adjust.surface} aria-describedby="adjust-how">
            {top.bar > 0 && <span className="adjust-bar-mark" style={{ height: top.bar }}><small>{T.adjust.behindBar}</small></span>}
          </div>
          <div className="adjust-panel">
            <p id="adjust-how"><b>{T.adjust.topOf(name)}</b> {T.adjust.how} {T.adjust.dimmed}</p>
            <Controls how="header" beside={map.beside} {...{ image, framed, px, move, saving, problem, onCancel }} onReset={() => setFramed(undefined)} onSave={() => onSave({ ...framing, header: framed && exact(framed) })} />
          </div>
        </div>,
        document.body,
      )}
    </>
  );
}

/** The largest round, on a chart of ties. */
const ROUND = 60;
type Where = "all" | Exclude<Frame, "header">;
/** How wide the fact box is in the panel, for the shape of an entry's own picture there. */
const BOX = 270;

/** The picture on cards, in rounds and in the fact box, placed in a window beside the real sizes. `shape`: the width and height of the first of its `places` on this screen; with several, all of them can be moved together. */
export function AdjustCards({ owner, sha, title, framing, map, name, saving, problem, onCancel, onSave, shape, places }: Omit<Adjusted, "owner"> & { owner?: string; sha?: string; title?: string; shape: [number, number]; places: Exclude<Where, "all">[] }) {
  const [draft, setDraft] = useState(framing);
  const [where, setWhere] = useState<Where>(places.length > 1 ? "all" : places[0]);
  const [px, setPx] = useState<Pixels | null>(null);
  const surface = useRef<HTMLDivElement>(null);
  const image = useImage(owner, sha);
  const frame = where === "all" ? places[0] : where;
  const sizeOf = (w: Where): [number, number] => {
    if (w === "round") return [ROUND, ROUND];
    return w === "box" && places[0] !== "box" ? [BOX, BOX / shapeOf(image && image !== "bad" ? image.width / image.height : 1)] : shape;
  };
  // While both move together, a place with a position of its own must not hide what is being moved.
  const ratio = window.devicePixelRatio || 1;
  const [across, down] = sizeOf(frame);
  // Unplaced it stands here as it does in the real place, whose size decides how far a small one is enlarged.
  const real = across;
  const base = image && image !== "bad" ? framedAs(frame, image, real * ratio, (real * ratio * down) / across) : undefined;
  const framed = (where === "all" ? draft.all : framedIn(draft, frame)) ?? base;
  const move: Move = (change) =>
    image && image !== "bad" && px && setDraft((d) => {
      const now = where === "all" ? d.all : framedIn(d, frame);
      return { ...d, [where]: change(now ?? base!, image, px.w, px.h, px.ratio) };
    });
  useDialogFocus(surface);
  useGestures(surface, move);
  // As large as fits in both ways, whatever the card's shape.
  const wide = Math.min(420, (260 * across) / down);
  const save = () => {
    const all = Object.entries(draft).filter(([, f]) => f) as [string, Framed][];
    onSave(Object.fromEntries(all.map(([key, f]) => [key, exact(f)])));
  };
  return createPortal(
    <div
      className="dialog-backdrop"
      onMouseDown={(e) => e.target === e.currentTarget && e.preventDefault()}
      onKeyDown={(e) => {
        if (e.key === "Escape") onCancel();
        else if (!keyed(e, move)) keepFocus(e);
      }}
    >
      <div className="dialog adjust-cards" tabIndex={-1} role="dialog" aria-modal="true" aria-label={title ?? T.adjust.cardsOf(name)}>
        <h2>{title ?? T.adjust.cardsOf(name)}</h2>
        <div className="adjust-both">
          <div className="adjust-large">
            <div
              ref={surface}
              className={`adjust-surface framed${frame === "round" ? " round" : ""}`}
              style={{ width: wide, aspectRatio: `${across} / ${down}` }}
              tabIndex={0}
              role="application"
              aria-label={T.adjust.surface}
              aria-describedby="adjust-how"
            >
              <Live key={frame} image={image} how={frame} framed={framed} map={map} onSize={setPx} />
            </div>
          </div>
          {places.length > 1 && (
            <fieldset className="adjust-where">
              <legend>{T.adjust.where}</legend>
              {(["all", ...places] as Where[]).map((w) => (
                <label key={w}>
                  <input type="radio" name="adjust-where" checked={where === w} onChange={() => setWhere(w)} />
                  <span>
                    {T.adjust.places[w]}
                    {w !== "all" && draft[w] && <small>{T.adjust.own}</small>}
                  </span>
                  {w !== "all" && (
                    <span className={w === "round" ? "seal" : "adjust-real"} style={w === "round" ? undefined : { width: Math.min(sizeOf(w)[0], shape[0]), aspectRatio: sizeOf(w).join(" / ") }}>
                      <Live image={image} how={w} framed={framedIn(draft, w)} map={map} />
                    </span>
                  )}
                </label>
              ))}
            </fieldset>
          )}
        </div>
        <p id="adjust-how">{T.adjust.how}</p>
        <Controls
          how={frame}
          less={px ? (real * ratio) / px.w : 1}
          {...{ image, framed, px, move, saving, problem, onCancel }}
          onReset={() => setDraft(({ header }) => (header ? { header } : {}))}
          onSave={save}
        />
      </div>
    </div>,
    document.body,
  );
}
