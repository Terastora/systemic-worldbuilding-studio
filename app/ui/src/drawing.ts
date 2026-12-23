// Every picture and drawn map on the screen is drawn here, in the screen's own pixels: anything else is blurred.
import { assetData } from "./api";
import { drawTerrain, PALETTES } from "./drawTerrain";

/** `header`: the top of a page. `card`: cards and rounds. `round`: on a chart, always filled. `tile`: the gallery. `whole`: the large view. */
export type How = "header" | "card" | "round" | "tile" | "whole";
type Size = { width: number; height: number };
type Place = [x: number, y: number, w: number, h: number];

/** How many times its own size a picture is shown at most, where it may be enlarged at all. */
const MOST_ENLARGED = 1.5;
/** How much of a picture too narrow for its header melts into the map. */
const MELTS = 0.45;

/** Where a picture goes in `w` × `h` pixels of the screen. Null: it is too low for the header, so only the map shows. */
export function place(how: How, { width, height }: Size, w: number, h: number): Place | null {
  const fill = Math.max(w / width, h / height);
  const own = how === "header" && fill > 1;
  // Beside the map, it grows no more than it must to be as high as the header.
  const high = Math.max(1, h / height);
  if (own && high > MOST_ENLARGED) return null;
  const scale = how === "whole" ? Math.min(1, w / width, h / height) : Math.min(fill, how === "round" ? Infinity : own ? high : MOST_ENLARGED);
  const [pw, ph] = [Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale))];
  // Cropped, more of the top is kept: that is where faces and skylines are.
  const top = ph > h && how !== "tile" ? 0.35 : 0.5;
  return [own && pw < w ? w - pw : Math.round((w - pw) / 2), Math.round((h - ph) * top), pw, ph];
}

/** Tells an element's size in the screen's own pixels, and their number to one of the page, now and whenever either changes. */
export function watchPixels(el: Element, changed: (w: number, h: number, ratio: number) => void): () => void {
  const sized = new ResizeObserver((all) => {
    const e = all[all.length - 1];
    const exact = e.devicePixelContentBoxSize?.[0];
    const ratio = window.devicePixelRatio || 1;
    const w = exact?.inlineSize ?? Math.round(e.contentRect.width * ratio);
    const h = exact?.blockSize ?? Math.round(e.contentRect.height * ratio);
    changed(w, h, ratio);
  });
  let scale: MediaQueryList | undefined;
  const watch = () => {
    scale?.removeEventListener("change", watch);
    // Another scaling of the screen may leave the size as it is, which the observer alone doesn't tell.
    scale = window.matchMedia?.(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
    scale?.addEventListener("change", watch);
    sized.unobserve(el);
    try {
      sized.observe(el, { box: "device-pixel-content-box" });
    } catch {
      sized.observe(el); // Linux' web view doesn't know that box.
    }
  };
  watch();
  return () => {
    sized.disconnect();
    scale?.removeEventListener("change", watch);
  };
}

const blank = (w: number, h: number) => Object.assign(document.createElement("canvas"), { width: w, height: h });

/**
 * The picture at its place in `w` × `h` pixels, and nothing around it. Made smaller by halves until it is within twice the
 * size: one large step skips pixels in some browsers, and with them fine lines. The last step takes the browser's best
 * method; it is slow and holds up the page, so it gets no more than the part that shows.
 */
export async function drawnAt(image: ImageBitmap, [x, y, pw, ph]: Place, w: number, h: number): Promise<HTMLCanvasElement> {
  const [left, top] = [Math.max(0, x), Math.max(0, y)];
  const [vw, vh] = [Math.min(w, x + pw) - left, Math.min(h, y + ph) - top];
  const [across, down] = [image.width / pw, image.height / ph];
  let [sx, sy] = [Math.round((left - x) * across), Math.round((top - y) * down)];
  let [sw, sh] = [Math.min(image.width - sx, Math.max(1, Math.round(vw * across))), Math.min(image.height - sy, Math.max(1, Math.round(vh * down)))];
  let from: ImageBitmap | HTMLCanvasElement = image;
  const use = (next: HTMLCanvasElement) => {
    if (from instanceof HTMLCanvasElement) from.width = 0; // Its memory, at once.
    from = next;
  };
  while (sw > 2 * vw || sh > 2 * vh) {
    const half = blank(Math.max(vw, Math.ceil(sw / 2)), Math.max(vh, Math.ceil(sh / 2)));
    half.getContext("2d")!.drawImage(from, sx, sy, sw, sh, 0, 0, half.width, half.height);
    use(half);
    [sx, sy, sw, sh] = [0, 0, half.width, half.height];
  }
  const made = blank(w, h);
  const pen = made.getContext("2d")!;
  pen.imageSmoothingQuality = "high";
  if (sw > vw || sh > vh) {
    const last = await createImageBitmap(from, sx, sy, sw, sh, { resizeWidth: vw, resizeHeight: vh, resizeQuality: "high" });
    pen.drawImage(last, left, top);
    last.close();
  } else pen.drawImage(from, sx, sy, sw, sh, left, top, vw, vh);
  use(made);
  return made;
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
 * Reads and decodes one picture at a time: a large one takes up to 60 MB. One not `wanted` any more is passed over;
 * an `urgent` one goes before all that wait.
 */
export function decoded(read: () => Promise<ArrayBuffer>, wanted: () => boolean, use: (image: ImageBitmap) => Promise<void>, urgent = false): Promise<void> {
  const job = async () => {
    if (!wanted()) return;
    const image = await createImageBitmap(new Blob([await read()]));
    try {
      if (wanted()) await use(image);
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

/** A picture as it lies over the map; `covers`: nothing of the map shows. Null: only the map. */
type Layer = { canvas: HTMLCanvasElement; covers: boolean } | null;
/** The ones drawn last, so that coming back decodes nothing again; the oldest go first. */
const kept = new Map<string, Layer>();
/** About 64 MB. */
const MOST_PIXELS = 16e6;
const keep = (key: string, layer: Layer) => {
  kept.delete(key);
  kept.set(key, layer);
  const pixels = (l: Layer) => (l ? l.canvas.width * l.canvas.height : 0);
  let sum = [...kept.values()].reduce((n, l) => n + pixels(l), 0);
  for (const [old, l] of kept) {
    if (sum <= MOST_PIXELS || old === key) return;
    sum -= pixels(l);
    kept.delete(old);
  }
};

export type Picture = { sha: string; read: () => Promise<ArrayBuffer> };

async function layer({ sha, read }: Picture, how: How, w: number, h: number, wanted: () => boolean): Promise<Layer | undefined> {
  const key = `${sha} ${how} ${w}x${h}`;
  if (!kept.has(key)) {
    await decoded(
      read,
      () => wanted() && !kept.has(key), // The same one may have waited twice.
      async (image) => {
        const at = place(how, image, w, h);
        if (!at) return keep(key, null);
        const canvas = await drawnAt(image, at, w, h);
        const [x, , pw, ph] = at;
        if (how === "header" && x > 0) {
          const pen = canvas.getContext("2d")!;
          const melt = pen.createLinearGradient(x, 0, x + pw * MELTS, 0);
          melt.addColorStop(0, "transparent");
          melt.addColorStop(1, "#000");
          pen.globalCompositeOperation = "destination-in";
          pen.fillStyle = melt;
          pen.fillRect(0, 0, w, h);
        }
        keep(key, { canvas, covers: pw >= w && ph >= h });
      },
      how === "header",
    );
  }
  const made = kept.get(key);
  if (made !== undefined) keep(key, made);
  return made;
}

/** A picture filling `side` × `side` pixels, for a drawing of its own. Undefined: not wanted any more. */
export const square = async (sha: string, side: number, wanted: () => boolean) => (await layer({ sha, read: () => assetData(sha) }, "round", side, side, wanted))?.canvas;

type Drawn = { seed: string; zoom: number; theme: "dark" | "light"; how: How; picture?: Picture; list?: boolean; told?: (shows: "picture" | "map" | "bad") => void };

/**
 * Keeps a canvas filled with a picture, or the drawn map where there is none, once it is seen. One in a `list` is drawn
 * shortly before that and let go when it is out of view.
 */
export function fill(canvas: HTMLCanvasElement, { seed, zoom, theme, how, picture, list, told }: Drawn): () => void {
  if (typeof IntersectionObserver === "undefined") return () => {}; // The test browser has no layout to draw for.
  let near = false;
  /** Counts drawings: only the latest is still wanted. */
  let turn = 0;
  let drawn = "";
  let [w, h, ratio] = [0, 0, 1];
  /** At the size it was made for: the canvas may have another by now, and back at this one nothing is drawn again. */
  const paint = (over: Layer, w: number, h: number, ratio: number) => {
    [canvas.width, canvas.height] = [w, h];
    const pen = canvas.getContext("2d");
    if (!pen) return;
    if (!over?.covers) {
      // A map is soft: more pixels than this only cost time.
      const less = Math.min(1, 1.5 / ratio);
      const map = blank(Math.ceil(w * less), Math.ceil(h * less));
      const pixels = drawTerrain(seed, map.width, map.height, zoom, PALETTES[theme], ratio * less);
      map.getContext("2d")!.putImageData(new ImageData(pixels, map.width, map.height), 0, 0);
      pen.drawImage(map, 0, 0, w, h);
    }
    if (over) pen.drawImage(over.canvas, 0, 0);
    told?.(over ? "picture" : "map");
  };
  const draw = () => {
    const size = [w, h, ratio] as const;
    const now = size.join(" ");
    if (!near || !w || !h || drawn === now) return;
    drawn = now;
    const mine = ++turn;
    const wanted = () => mine === turn;
    if (!picture) return paint(null, ...size);
    layer(picture, how, w, h, wanted).then(
      (over) => wanted() && over !== undefined && paint(over, ...size),
      () => {
        if (!wanted()) return;
        if (how !== "tile") paint(null, ...size);
        told?.("bad");
      },
    );
  };
  const seen = new IntersectionObserver(
    (all) => {
      near = all[all.length - 1].isIntersecting;
      if (near) return draw();
      if (!list) return;
      turn++;
      canvas.width = canvas.height = 0;
      drawn = "";
    },
    list ? { root: canvas.closest(".page"), rootMargin: "300px" } : {},
  );
  // While the window is being resized the old drawing stretches; it is made anew once that settles.
  let settle: ReturnType<typeof setTimeout>;
  const unwatch = watchPixels(canvas, (...now) => {
    const first = !w;
    [w, h, ratio] = now;
    clearTimeout(settle);
    if (first) draw();
    else settle = setTimeout(draw, 100);
  });
  seen.observe(canvas);
  return () => {
    turn = -1;
    seen.disconnect();
    unwatch();
    clearTimeout(settle);
  };
}
