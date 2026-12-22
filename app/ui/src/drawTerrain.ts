// The drawn map behind a page (redesign "Chart"): decoration, the same every time for the same id. Not real geography.

export type Colour = [number, number, number];
export type Palette = { land: [Colour, Colour]; sea: [Colour, Colour]; landLine: Colour; seaLine: Colour; coast: Colour; lines: [number, number] };

export const PALETTES: Record<"dark" | "light", Palette> = {
  dark: { land: [[38, 72, 78], [68, 94, 82]], sea: [[17, 48, 64], [10, 26, 36]], landLine: [214, 205, 170], seaLine: [92, 150, 168], coast: [255, 133, 98], lines: [0.5, 0.34] },
  light: { land: [[240, 232, 205], [222, 210, 170]], sea: [[212, 230, 235], [168, 203, 214]], landLine: [122, 100, 52], seaLine: [52, 110, 130], coast: [194, 71, 42], lines: [0.45, 0.45] },
};

const SEA = 0.47;
const LINES = 30;
/** Heights are worked out every few pixels and blended between: far quicker, and the lines stay smooth. */
const STEP = 4;

/** Heights from 0 to 1 at any point, decided by the seed alone. */
function heights(seed: string) {
  let s = 0;
  for (const c of seed) s = (Math.imul(s, 31) + c.charCodeAt(0)) >>> 0;
  const corner = (x: number, y: number) => {
    let n = (Math.imul(x, 374761393) + Math.imul(y, 668265263) + s) | 0;
    n = Math.imul(n ^ (n >>> 13), 1274126177);
    return ((n ^ (n >>> 16)) >>> 0) / 4294967295;
  };
  const ease = (t: number) => t * t * t * (t * (t * 6 - 15) + 10);
  const noise = (x: number, y: number) => {
    const [i, j] = [Math.floor(x), Math.floor(y)];
    const [a, b] = [ease(x - i), ease(y - j)];
    return (corner(i, j) * (1 - a) + corner(i + 1, j) * a) * (1 - b) + (corner(i, j + 1) * (1 - a) + corner(i + 1, j + 1) * a) * b;
  };
  return (x: number, y: number) => noise(x, y) * 0.6 + noise(x * 2.1 + 9, y * 2.1) * 0.26 + noise(x * 4.3, y * 4.3 + 5) * 0.1 + noise(x * 9, y * 9) * 0.04;
}

/** RGBA pixels of a map with contour lines. `zoom` is the size of its larger features in pixels, `ratio` the screen's pixel ratio. */
export function drawTerrain(seed: string, width: number, height: number, zoom: number, palette: Palette, ratio = 1): Uint8ClampedArray<ArrayBuffer> {
  const at = heights(seed);
  const across = Math.ceil(width / STEP) + 2;
  const coarse = new Float32Array(across * (Math.ceil(height / STEP) + 2));
  for (let i = 0; i < coarse.length; i++) coarse[i] = at(((i % across) * STEP) / (zoom * ratio), (Math.floor(i / across) * STEP) / (zoom * ratio));
  const field = new Float32Array((width + 1) * (height + 1));
  for (let y = 0; y <= height; y++) {
    const row = Math.floor(y / STEP) * across;
    const b = (y % STEP) / STEP;
    for (let x = 0; x <= width; x++) {
      const i = row + Math.floor(x / STEP);
      const a = (x % STEP) / STEP;
      field[y * (width + 1) + x] = (coarse[i] * (1 - a) + coarse[i + 1] * a) * (1 - b) + (coarse[i + across] * (1 - a) + coarse[i + across + 1] * a) * b;
    }
  }
  const pixels = new Uint8ClampedArray(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const i = y * (width + 1) + x;
      const h = field[i];
      const slope = (Math.hypot(field[i + 1] - h, field[i + width + 1] - h) * LINES + 1e-5) * ratio;
      const level = Math.round(h * LINES);
      const major = level % 5 === 0;
      const land = h > SEA;
      const line = Math.max(0, 1 - Math.max(0, Math.abs(h * LINES - level) / slope - (major ? 0.45 : 0.1))) * (major ? 1 : 0.55) * palette.lines[land ? 0 : 1];
      const coast = Math.min(1, Math.max(0, 1.6 - (Math.abs(h - SEA) * LINES) / slope));
      const far = Math.min(1, Math.abs(h - SEA) * 4);
      const [near, end] = land ? palette.land : palette.sea;
      const ink = land ? palette.landLine : palette.seaLine;
      for (let c = 0; c < 3; c++) {
        const ground = near[c] + (end[c] - near[c]) * far;
        const drawn = ground + (ink[c] - ground) * line;
        pixels[(y * width + x) * 4 + c] = drawn + (palette.coast[c] - drawn) * coast;
      }
      pixels[(y * width + x) * 4 + 3] = 255;
    }
  }
  return pixels;
}
