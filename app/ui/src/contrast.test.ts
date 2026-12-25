import { expect, test } from "vitest";
import css from "./theme.css?raw";
import { readInk } from "./drawGraph";

// The theme's own colours (#14). Text over maps and pictures needs real pixels, and is measured in the running app.
type Rgb = number[];
const themes = Object.fromEntries(
  (["dark", "light"] as const).map((theme) => {
    const block = css.slice(css.indexOf(`:root[data-theme="${theme}"] {`)).split("}")[0];
    return [theme, Object.fromEntries([...block.matchAll(/--([\w-]+): ([^;]+);/g)].map((m) => [m[1], m[2]]))];
  }),
);
function rgba(color: string): number[] {
  const hex = /^#(..)(..)(..)$/.exec(color);
  return hex ? [...hex.slice(1).map((h) => parseInt(h, 16)), 1] : color.match(/[\d.]+/g)!.map(Number);
}
const over = (top: number[], under: Rgb): Rgb => under.map((u, i) => top[i] * top[3] + u * (1 - top[3]));
const light = (c: Rgb) => {
  const [r, g, b] = c.map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const ratio = (a: Rgb, b: Rgb) => (Math.max(light(a), light(b)) + 0.05) / (Math.min(light(a), light(b)) + 0.05);

/** What lies on what: colour, background (tints over a surface, from the top down), least contrast. */
const pairs: [string, string[], number][] = [
  ...["bg", "panel", "raised"].flatMap((under): [string, string[], number][] => [
    ...["fg", "strong", "muted", "link", "error"].map((c): [string, string[], number] => [c, [under], 4.5]),
    ["fg", ["hover", under], 4.5],
    ["strong", ["hover", under], 4.5],
    ["edge", [under], 3],
    ["link", [under], 3], // the focus ring
    ["accent", [under], 3],
  ]),
  ...["fg", "strong", "muted", "link"].map((c): [string, string[], number] => [c, ["selected", "raised"], 4.5]),
  ["muted", ["selected", "panel"], 4.5],
  ["strong", ["selected", "panel"], 4.5],
  ...["fg", "strong", "muted"].map((c): [string, string[], number] => [c, ["selected", "bg"], 4.5]), // a picked unused file
  ["muted", ["hover", "panel"], 4.5],
  ...["bg", "panel"].map((under): [string, string[], number] => ["mark", [under], 3]), // an entry on a chart of ties
  ["accent-fg", ["accent"], 4.5],
  ["tag-fg", ["tag-bg"], 4.5],
  ["error", ["error-bg"], 4.5],
  ["strong", ["border-strong"], 4.5],
  ...["fg", "strong", "muted", "link"].flatMap((c): [string, string[], number][] => [[c, ["back-bg", "raised"], 4.5], [c, ["away-bg", "raised"], 4.5]]),
  ["back", ["back-bg", "raised"], 4.5],
  ["back", ["bg"], 4.5],
  ["back", ["raised"], 4.5], // a text in a calculation
  ["fg", ["away-bg", "bg"], 4.5],
  ["error", ["away-bg", "raised"], 4.5],
];
// The world as of a date (#26) has its own ground, and the colours of the theme on it.
for (const [theme, at] of [["dark", "\n.past {"], ["light", ':root[data-theme="light"] .past {']]) {
  const block = css.slice(css.indexOf(at)).split("}")[0];
  themes[`${theme} sepia`] = { ...themes[theme], ...Object.fromEntries([...block.matchAll(/--([\w-]+): ([^;]+);/g)].map((m) => [m[1], m[2]])) };
}
for (const [theme, color] of Object.entries(themes))
  test(`the ${theme} theme's colours are far enough apart`, () => {
    const low = pairs.flatMap(([c, layers, least]) => {
      const under = layers.reduceRight<Rgb>((below, layer) => over(rgba(color[layer]), below), [0, 0, 0]);
      const r = ratio(over(rgba(color[c]), under), under);
      return r < least ? [`${c} on ${layers.join(" on ")}: ${r.toFixed(2)}, needs ${least}`] : [];
    });
    expect(low).toEqual([]);
  });

test("the chart of ties follows Windows' high contrast", () => {
  const forced = css.slice(css.indexOf("@media (forced-colors: active)"));
  const bordered = forced.slice(0, forced.indexOf("border: 1px solid;"));
  for (const panel of [".ties-key", ".ties-card", ".ties-list", ".ties-zoom"]) expect(bordered).toContain(panel);
  window.matchMedia = ((query: string) => ({ matches: query === "(forced-colors: active)" })) as unknown as typeof window.matchMedia;
  try {
    const ink = readInk();
    expect(ink.panel).not.toBe(ink.fg);
    expect(ink.accent).not.toBe(ink.fg);
    expect([ink.fg, ink.panel, ink.accent].every(Boolean)).toBe(true);
  } finally {
    Reflect.deleteProperty(window, "matchMedia");
  }
});
