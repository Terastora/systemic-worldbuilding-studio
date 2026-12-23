// Every picture and drawn map on the screen is drawn here, in the screen's own pixels: anything else is blurred.
import { assetData } from "./api";
import { drawTerrain, PALETTES } from "./drawTerrain";

/** `header`: the top of a page. `card`: a card. `round`: a seal in a list or on a chart, always filled unasked. `box`: the fact box. `tile`: the gallery. `whole`: the large view. */
export type How = "header" | "card" | "round" | "box" | "tile" | "whole";
/** Across, down, size: see `Framed` in the core's pictures.rs. */
export type Framed = [number, number, number];
type Size = { width: number; height: number };
export type Place = [x: number, y: number, w: number, h: number];

/** How many times its own size a picture is shown at most, where it may be enlarged at all. */
export const MOST_ENLARGED = 1.5;
/** How much of a picture too narrow for its header melts into the map; and at each side where both are free. */
const MELTS = 0.45;
const MELTS_BOTH = 0.2;

const atRight = (pw: number, w: number, beside: number) => (pw < w ? Math.max(0, Math.round(w - beside - pw)) : Math.round((w - pw) / 2));

/** Where a picture goes in `w` × `h` pixels of the screen. Null: it is too low for the header, so only the map shows. `set`: as the author placed it, without our limits. `beside`: how much of the right a panel covers, which a narrow one unasked stays clear of. */
export function place(how: How, { width, height }: Size, w: number, h: number, set?: Framed, beside = 0): Place | null {
  const fill = Math.max(w / width, h / height);
  if (set) {
    const [pw, ph] = [Math.max(1, Math.round(width * fill * set[2])), Math.max(1, Math.round(height * fill * set[2]))];
    return [Math.round((w - pw) * set[0]) || 0, Math.round((h - ph) * set[1]) || 0, pw, ph]; // Never −0.
  }
  const own = how === "header" && fill > 1;
  // Beside the map, it grows no more than it must to be as high as the header.
  const high = Math.max(1, h / height);
  if (own && high > MOST_ENLARGED) return null;
  const scale = how === "whole" ? Math.min(1, w / width, h / height) : Math.min(fill, how === "round" ? Infinity : own ? high : MOST_ENLARGED);
  const [pw, ph] = [Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale))];
  // Cropped, more of the top is kept: that is where faces and skylines are.
  const top = ph > h && how !== "tile" ? 0.35 : 0.5;
  return [own ? atRight(pw, w, beside) : Math.round((w - pw) / 2), Math.round((h - ph) * top), pw, ph];
}

/** The largest the author can make a picture, in times filling its frame. */
export const LARGEST = 4;
/** The smallest: a quarter, or less where only that shows a very long picture whole. */
export const smallest = ({ width, height }: Size, w: number, h: number) =>
  Math.max(0.05, Math.min(0.25, Math.min(w / width, h / height) / Math.max(w / width, h / height)));
const between = (least: number, n: number, most: number) => Math.min(most, Math.max(least, n));
/** The share for a picture that stands `at` in a frame with this much `room`; `was`: with none, every share is the same. */
const share = (at: number, room: number, was: number) => (Math.abs(room) < 1 ? was : between(0, at / room, 1));

/** What the author starts from: the picture as it stands unasked. One that isn't shown stands whole at the right. */
export function framedAs(how: How, image: Size, w: number, h: number, beside = 0): Framed {
  const fill = Math.max(w / image.width, h / image.height);
  const at = place(how, image, w, h, undefined, beside);
  if (!at) {
    const size = Math.max(smallest(image, w, h), h / image.height / fill);
    const pw = image.width * fill * size;
    return [share(atRight(pw, w, beside), w - pw, 0.5), 0.5, size];
  }
  const [x, y, pw, ph] = at;
  return [share(x, w - pw, 0.5), share(y, h - ph, 0.35), between(smallest(image, w, h), pw / image.width / fill, LARGEST)];
}
/** Pushed by so many pixels; it stops at the edges of the frame. */
export function moved([x, y, size]: Framed, image: Size, w: number, h: number, dx: number, dy: number): Framed {
  const scale = Math.max(w / image.width, h / image.height) * size;
  const [across, down] = [w - image.width * scale, h - image.height * scale];
  return [share(across * x + dx, across, x), share(down * y + dy, down, y), size];
}
/** Another size; what is at `around` in the frame stays there. */
export function resized([x, y, size]: Framed, image: Size, w: number, h: number, to: number, around?: [number, number]): Framed {
  const next = between(smallest(image, w, h), to, LARGEST);
  if (!around) return [x, y, next];
  const fill = Math.max(w / image.width, h / image.height);
  const one = (p: number, frame: number, side: number, on: number) =>
    share(on - ((on - (frame - side * fill * size) * p) * next) / size, frame - side * fill * next, p);
  return [one(x, w, image.width, around[0]), one(y, h, image.height, around[1]), next];
}

/** Lets a picture melt into the map at every edge the frame leaves free. */
export function melt(pen: CanvasRenderingContext2D, [x, y, pw, ph]: Place, w: number, h: number) {
  const [left, right, top, bottom] = [x > 0, x + pw < w, y > 0, y + ph < h];
  const across = pw * (left && right ? MELTS_BOTH : MELTS);
  const down = ph * (top && bottom ? MELTS_BOTH : MELTS);
  pen.globalCompositeOperation = "destination-in";
  for (const [free, x0, y0, x1, y1] of [
    [left, x, 0, x + across, 0],
    [right, x + pw, 0, x + pw - across, 0],
    [top, 0, y, 0, y + down],
    [bottom, 0, y + ph, 0, y + ph - down],
  ] as const) {
    if (!free) continue;
    const fade = pen.createLinearGradient(x0, y0, x1, y1);
    fade.addColorStop(0, "transparent");
    fade.addColorStop(1, "#000");
    pen.fillStyle = fade;
    pen.fillRect(0, 0, w, h);
  }
  pen.globalCompositeOperation = "source-over";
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

export const blank = (w: number, h: number) => Object.assign(document.createElement("canvas"), { width: w, height: h });

/**
 * The picture at its place in `w` × `h` pixels, and nothing around it. Made smaller by halves until it is within twice the
 * size: one large step skips pixels in some browsers, and with them fine lines. The last step takes the browser's best
 * method; it is slow and holds up the page, so it gets no more than the part that shows.
 */
export async function drawnAt(image: ImageBitmap, [x, y, pw, ph]: Place, w: number, h: number): Promise<HTMLCanvasElement> {
  const [left, top] = [Math.max(0, x), Math.max(0, y)];
  const [vw, vh] = [Math.min(w, x + pw) - left, Math.min(h, y + ph) - top];
  const [across, down] = [image.width / pw, image.height / ph];
  // Enlarged, one pixel of the picture is many of the screen: rounded, it would stand elsewhere than while it was placed.
  const whole = across > 1 || down > 1 ? Math.round : (n: number) => n;
  let [sx, sy] = [whole((left - x) * across), whole((top - y) * down)];
  let [sw, sh] = [Math.min(image.width - sx, whole(vw * across) || 1), Math.min(image.height - sy, whole(vh * down) || 1)];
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
/** The drawn map for `w` × `h` pixels. It is soft: more pixels than this only cost time. */
export function drawnMap(seed: string, zoom: number, theme: "dark" | "light", w: number, h: number, ratio: number) {
  const less = Math.min(1, 1.5 / ratio);
  const map = blank(Math.ceil(w * less), Math.ceil(h * less));
  const pixels = drawTerrain(seed, map.width, map.height, zoom, PALETTES[theme], ratio * less);
  map.getContext("2d")!.putImageData(new ImageData(pixels, map.width, map.height), 0, 0);
  return map;
}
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

async function layer({ sha, read }: Picture, how: How, set: Framed | undefined, w: number, h: number, wanted: () => boolean, beside = 0): Promise<Layer | undefined> {
  const key = `${sha} ${how} ${w}x${h} ${set ?? beside}`;
  if (!kept.has(key)) {
    await decoded(
      read,
      () => wanted() && !kept.has(key), // The same one may have waited twice.
      async (image) => {
        const at = place(how, image, w, h, set, beside);
        if (!at) return keep(key, null);
        const canvas = await drawnAt(image, at, w, h);
        const [, , pw, ph] = at;
        if (set || how === "header") melt(canvas.getContext("2d")!, at, w, h);
        keep(key, { canvas, covers: pw >= w && ph >= h });
      },
      how === "header",
    );
  }
  const made = kept.get(key);
  if (made !== undefined) keep(key, made);
  return made;
}

/** A picture in `side` × `side` pixels, for a drawing of its own; `set`: as the author placed it in rounds. Undefined: not wanted any more. */
export const square = async (sha: string, side: number, wanted: () => boolean, set?: Framed) => (await layer({ sha, read: () => assetData(sha) }, "round", set, side, side, wanted))?.canvas;

type Drawn = { seed: string; zoom: number; theme: "dark" | "light"; how: How; picture?: Picture; set?: Framed; /** In pixels of the page; see `place`. */ beside?: number; list?: boolean; told?: (shows: "picture" | "map" | "bad") => void };

/**
 * Keeps a canvas filled with a picture, or the drawn map where there is none, once it is seen. One in a `list` is drawn
 * shortly before that and let go when it is out of view.
 */
export function fill(canvas: HTMLCanvasElement, { seed, zoom, theme, how, picture, set, beside = 0, list, told }: Drawn): () => void {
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
    if (!over?.covers) pen.drawImage(drawnMap(seed, zoom, theme, w, h, ratio), 0, 0, w, h);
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
    layer(picture, how, set, w, h, wanted, beside * ratio).then(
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
