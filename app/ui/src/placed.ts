// Pictures that stand in an article (docs/superpowers/specs/2026-12-23-pictures-in-text-design.md): how they are written,
// `![caption](swu://asset/<sha256> "right 40%")`, and what the editor holds of that. The caption and the title are kept
// as they were written, so that a change to one leaves the other's bytes alone.
import { Node as TipTapNode } from "@tiptap/core";
import MarkdownIt from "markdown-it";

const ASSET = "swu://asset/";
/** The checksum an address leads to; null for anything but a stored file. */
export const shaOf = (address: string): string | null => /^swu:\/\/asset\/([0-9a-f]{64})$/.exec(address)?.[1] ?? null;
/** Every picture a text mentions. */
export const picturesIn = (text: string) => new Set([...text.matchAll(/swu:\/\/asset\/([0-9a-f]{64})/g)].map((m) => m[1]));

export const SIDES = ["left", "middle", "right", "full"] as const;
export type Side = (typeof SIDES)[number];
/** `width` in % of the text column. */
export type Look = { side: Side; width: number };
export const [LEAST, MOST] = [15, 100];
/** Wider than this, too little room is left for text beside it. */
const MOST_BESIDE = 60;

const SIDE = /(?<![^\s])(left|right|middle|full)(?!\S)/i;
const WIDTH = /(?<![^\s])(\d{1,3})%(?!\S)/;
export const lookOf = (title: string): Look => {
  const side = (SIDE.exec(title)?.[1].toLowerCase() ?? "middle") as Side;
  const width = Number(WIDTH.exec(title)?.[1] ?? (side === "middle" ? 60 : 40));
  return { side, width: side === "full" ? MOST : Math.min(MOST, Math.max(LEAST, width)) };
};
/** The title with another side or width; its other words stay. */
export function withLook(title: string, { side, width }: Partial<Look>): string {
  const put = (t: string, is: RegExp, word: string) => (is.test(t) ? t.replace(is, word) : `${word} ${t}`.trim());
  const sized = width === undefined ? title : put(title, WIDTH, `${width}%`);
  return side ? put(sized, SIDE, side) : sized;
}

const inline = new MarkdownIt();
/** A caption's Markdown as plain text. */
export const captionOf = (alt: string) => (alt ? inline.renderer.renderInlineAsText(inline.parseInline(alt, {})[0].children ?? [], inline.options, {}) : "");

/** Its class and style, wherever it is shown. */
export const framed = ({ side, width }: Look) => ({ className: `placed ${side}${width > MOST_BESIDE && side !== "middle" ? " alone" : ""}`, width: `${width}%` });

export const Picture = TipTapNode.create({
  name: "picture",
  // Only the article itself holds pictures, not a list or a quote: there Markdown would nest them.
  group: "standing",
  atom: true,
  addAttributes: () => ({ sha: { default: "", rendered: false }, alt: { default: "", rendered: false }, title: { default: "", rendered: false } }),
  parseHTML: () => [
    {
      tag: "figure[data-asset]",
      getAttrs: (el) => (shaOf(ASSET + el.dataset.asset) ? { sha: el.dataset.asset, alt: el.dataset.alt ?? "", title: el.dataset.look ?? "" } : false),
    },
  ],
  renderHTML: ({ node: { attrs } }) => {
    const { className, width } = framed(lookOf(attrs.title));
    return ["figure", { class: className, style: `--w: ${width}`, "data-asset": attrs.sha, "data-alt": attrs.alt, "data-look": attrs.title }, ["figcaption", {}, captionOf(attrs.alt)]];
  },
  renderText: ({ node }) => captionOf(node.attrs.alt),
});
export const Article = TipTapNode.create({ name: "doc", topNode: true, content: "(block | standing)+" });

type State = Parameters<Parameters<InstanceType<typeof MarkdownIt>["core"]["ruler"]["push"]>[1]>[0];
/** Makes one token of a paragraph that is only a stored picture. */
export function standingPictures(state: State) {
  state.tokens = state.tokens.filter((t, i, all) => {
    const only = (inline?: (typeof all)[number]) => (inline?.level === 1 && inline.type === "inline" && inline.children?.length === 1 && inline.children[0].type === "image" ? inline.children[0] : null);
    if (t.type === "paragraph_open" && t.level === 0) {
      const image = only(all[i + 1]);
      const sha = image && shaOf(String(image.attrGet("src")));
      if (sha) Object.assign(t, { type: "picture", nesting: 0, meta: { sha, alt: image.content, title: image.attrGet("title") ?? "" } });
      return true;
    }
    // What was between it and its end is in it now.
    return all[i - 1]?.type !== "picture" && all[i - 2]?.type !== "picture";
  });
}
export const addressOf = (sha: string) => ASSET + sha;
