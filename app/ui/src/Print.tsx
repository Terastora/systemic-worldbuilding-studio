import { useEffect, useRef, useState } from "react";
import { assetData } from "./api";
import { T } from "./texts";

/** Pictures as they were last drawn small, so that scrolling back decodes nothing again; the oldest go first. `whole`: it is no larger than this itself. */
type Small = { canvas: HTMLCanvasElement; whole: boolean };
const kept = new Map<string, Small>();
/** How many times its own size a picture is shown at most. */
const MOST_ENLARGED = 1.5;
/** About 64 MB. */
const MOST_PIXELS = 16e6;
const keep = (sha: string, small: Small) => {
  kept.delete(sha);
  kept.set(sha, small);
  let pixels = [...kept.values()].reduce((n, { canvas: c }) => n + c.width * c.height, 0);
  for (const [old, { canvas }] of kept) {
    if (pixels <= MOST_PIXELS || old === sha) return;
    pixels -= canvas.width * canvas.height;
    kept.delete(old);
  }
};

/** Tells an element's size in the screen's own pixels, now and whenever it or the screen's scale changes: anything else is drawn blurred. */
export function watchPixels(el: Element, changed: (w: number, h: number) => void): () => void {
  const sized = new ResizeObserver(([e]) => {
    const exact = e.devicePixelContentBoxSize?.[0];
    const ratio = window.devicePixelRatio || 1;
    if (exact) changed(exact.inlineSize, exact.blockSize);
    else changed(Math.round(e.contentRect.width * ratio), Math.round(e.contentRect.height * ratio));
  });
  try {
    sized.observe(el, { box: "device-pixel-content-box" });
  } catch {
    sized.observe(el); // Linux' web view doesn't know that box.
  }
  return () => sized.disconnect();
}

/** Uses `image` at the size given. Made smaller by the browser's best method: drawing it smaller loses fine lines. */
export async function scaled(image: ImageBitmap, [w, h]: [number, number], use: (image: ImageBitmap) => void) {
  if (w >= image.width && h >= image.height) return use(image);
  const next = await createImageBitmap(image, { resizeWidth: w, resizeHeight: h, resizeQuality: "high" });
  try {
    use(next);
  } finally {
    next.close();
  }
}

let waiting: (() => Promise<void>)[] = [];
let busy = false;
const next = async () => {
  if (busy) return;
  busy = true;
  while (waiting.length) await waiting.shift()!();
  busy = false;
};
/**
 * Reads and decodes one picture at a time: a large one takes tens of MB. One not `wanted` any more is passed over;
 * an `urgent` one goes before all that wait.
 */
export function decoded(sha: string, wanted: () => boolean, size: (image: ImageBitmap) => [number, number], use: (image: ImageBitmap) => void, urgent = false): Promise<void> {
  const job = async () => {
    if (!wanted()) return;
    const image = await createImageBitmap(new Blob([await assetData(sha)]));
    try {
      if (wanted()) await scaled(image, size(image), (small) => wanted() && use(small));
    } finally {
      image.close();
    }
  };
  return new Promise((done, failed) => {
    const mine = () => job().then(done, failed);
    waiting = urgent ? [mine, ...waiting] : [...waiting, mine];
    void next();
  });
}

/** A stored picture, cropped to fill its parent. Drawn only near the view. Says nothing: what holds it has the name. */
export default function Print({ sha }: { sha: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [bad, setBad] = useState(false);
  useEffect(() => {
    const canvas = ref.current!;
    if (typeof IntersectionObserver === "undefined") return; // The test browser has no layout to draw for.
    setBad(false);
    let near = false;
    /** Counts drawings: only the latest is still wanted. */
    let turn = 0;
    let drawn = "";
    let [w, h] = [0, 0];
    const draw = () => {
      const size = `${w}x${h}`;
      if (!near || !w || !h || drawn === size) return;
      drawn = size;
      const cover = (of: { width: number; height: number }) => Math.max(w / of.width, h / of.height);
      const paint = (from: HTMLCanvasElement) => {
        // A small picture stands in the middle rather than being blown up.
        const scale = Math.min(cover(from), MOST_ENLARGED);
        setBad(false);
        canvas.width = w;
        canvas.height = h;
        const pen = canvas.getContext("2d")!;
        pen.imageSmoothingQuality = "high";
        // Whole pixels: half of one would blur it.
        pen.drawImage(from, Math.round((w - from.width * scale) / 2), Math.round((h - from.height * scale) / 2), from.width * scale, from.height * scale);
      };
      const small = kept.get(sha);
      if (small) {
        paint(small.canvas);
        const scale = cover(small.canvas);
        if (scale === 1 || (small.whole && scale > 1)) return;
      }
      const mine = ++turn;
      let whole = false;
      decoded(
        sha,
        () => mine === turn,
        (image) => {
          const scale = cover(image);
          whole = scale >= 1;
          return [Math.round(image.width * scale), Math.round(image.height * scale)];
        },
        (image) => {
          const next = document.createElement("canvas");
          next.width = image.width;
          next.height = image.height;
          next.getContext("2d")!.drawImage(image, 0, 0);
          keep(sha, { canvas: next, whole });
          paint(next);
        },
      ).catch(() => mine === turn && setBad(true));
    };
    const seen = new IntersectionObserver(
      (all) => {
        near = all[all.length - 1].isIntersecting;
        if (near) return draw();
        turn++;
        canvas.width = canvas.height = 0;
        drawn = "";
      },
      { root: canvas.closest(".page"), rootMargin: "300px" },
    );
    let settle: ReturnType<typeof setTimeout>;
    const unwatch = watchPixels(canvas, (width, height) => {
      const first = !w;
      [w, h] = [width, height];
      clearTimeout(settle);
      settle = setTimeout(draw, first ? 0 : 100);
    });
    seen.observe(canvas);
    return () => {
      turn = -1;
      seen.disconnect();
      unwatch();
      clearTimeout(settle);
    };
  }, [sha]);
  return (
    <>
      <canvas ref={ref} className="print" aria-hidden="true" />
      {bad && <span className="lost">{T.files.cannotShow}</span>}
    </>
  );
}
