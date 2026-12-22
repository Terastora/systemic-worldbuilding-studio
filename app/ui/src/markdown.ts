// Markdown to the visual editor's document and back, without touching text the author didn't edit (#20,
// ADR-0015). A body is split into top-level blocks that remember their exact source; an edited block is
// written fresh, every other byte is kept. What the editor can't represent stays as a raw block.
import { Mark, mergeAttributes, Node as TipTapNode } from "@tiptap/core";
import { BulletList, ListItem, OrderedList, TaskItem, TaskList } from "@tiptap/extension-list";
import { Table, TableCell, TableHeader, TableRow } from "@tiptap/extension-table";
import { type Node, type Schema } from "@tiptap/pm/model";
import StarterKit from "@tiptap/starter-kit";
import Code from "@tiptap/extension-code";
import MarkdownIt from "markdown-it";
import { MarkdownParser, MarkdownSerializer, type MarkdownSerializerState } from "prosemirror-markdown";

const ENTITY = "swu://entity/";
/** The entry a link address points at, or null for any other address. */
export const entityId = (href: string) => (href.startsWith(ENTITY) ? href.slice(ENTITY.length).split(/[?#]/)[0] || null : null);
export const entityHref = (id: string) => ENTITY + id;
/** A name as link text in Markdown source. */
export const escapeLabel = (name: string) => name.replace(/[\\`*_[\]~|]|<(?=[a-z/!?])|&(?=#|\w)/gi, "\\$&");

/** Links carry their address as data, never as an href, so nothing in a body can navigate or run. */
const Link = Mark.create({
  name: "link",
  priority: 1000,
  inclusive: false,
  addAttributes: () => ({ href: { default: "", rendered: false }, title: { default: null, rendered: false } }),
  parseHTML: () => [
    { tag: "a[data-href]", getAttrs: (el) => ({ href: el.getAttribute("data-href"), title: el.getAttribute("data-title") }) },
    { tag: "a[href]", getAttrs: (el) => (/^https?:/i.test(el.getAttribute("href") ?? "") ? { href: el.getAttribute("href") } : false) },
  ],
  renderHTML: ({ mark }) => ["a", { class: "body-link", "data-href": mark.attrs.href, "data-title": mark.attrs.title }, 0],
});

const RawBlock = TipTapNode.create({
  name: "rawBlock",
  group: "block",
  atom: true,
  addAttributes: () => ({ text: { default: "", rendered: false } }),
  parseHTML: () => [{ tag: "div[data-raw]", getAttrs: (el) => ({ text: el.getAttribute("data-raw") }) }],
  renderHTML: ({ node, HTMLAttributes }) => [
    "div",
    mergeAttributes(HTMLAttributes, { class: "raw-block", "data-raw": node.attrs.text }),
    ["span", {}, "Kept exactly as written: edit it in Markdown"],
    ["pre", {}, node.attrs.text],
  ],
});

const tight = { addAttributes(this: { parent?: () => object }) { return { ...this.parent?.(), tight: { default: true, rendered: false } }; } };

export const extensions = [
  StarterKit.configure({ link: false, underline: false, code: false, bulletList: false, orderedList: false, listItem: false }),
  BulletList.extend(tight),
  OrderedList.extend(tight),
  TaskList.extend(tight),
  ListItem,
  TaskItem.configure({ nested: true }),
  // Code may sit inside other marks, innermost, as in Markdown.
  Code.extend({ excludes: "", priority: 1 }),
  Link,
  RawBlock,
  // A Markdown table cell is one line of text.
  Table,
  TableRow,
  TableCell.extend({ content: "paragraph" }),
  TableHeader.extend({ content: "paragraph" }),
];

type Token = ReturnType<InstanceType<typeof MarkdownIt>["parse"]>[number];

/** GFM task lists; a list with only some tasks has no equivalent in the editor, so it is left unknown. */
function taskLists(tokens: Token[]) {
  tokens.forEach((list, i) => {
    if (list.type !== "bullet_list_open") return;
    const items: number[] = [];
    let end = i + 1;
    for (; tokens[end].level > list.level || tokens[end].type !== "bullet_list_close"; end++)
      if (tokens[end].level === list.level + 1 && tokens[end].type.startsWith("list_item")) items.push(end);
    const opens = items.filter((k) => tokens[k].type === "list_item_open");
    const box = (k: number) => {
      const first = tokens[k + 2]?.type === "inline" ? tokens[k + 2].children?.[0] : undefined;
      return first?.type === "text" && /^\[[ xX]\]\s/.test(first.content) ? first : undefined;
    };
    const tasks = opens.filter(box);
    if (tasks.length === 0) return;
    if (tasks.length < opens.length) {
      list.type = "mixed_list_open";
      return;
    }
    for (const k of opens) {
      const text = box(k)!;
      tokens[k].meta = { checked: text.content[1] !== " " };
      text.content = text.content.slice(3).trimStart();
    }
    for (const k of items) tokens[k].type = tokens[k].type.replace("list_item", "task_item");
    list.type = "task_list_open";
    tokens[end].type = "task_list_close";
  });
}

// HTML is recognised so that it can be kept raw; nothing here is ever rendered by markdown-it.
const md = new MarkdownIt({ html: true });
md.normalizeLink = (url) => url;
md.core.ruler.push("task_lists", (state) => taskLists(state.tokens));

const isTight = (tokens: Token[], i: number) => {
  while (tokens[++i]?.type.endsWith("_item_open"));
  return tokens[i]?.hidden ?? true;
};
const align = (t: Token) => ({ align: /text-align:\s*(\w+)/.exec(String(t.attrGet("style") ?? ""))?.[1] ?? null });

function parserFor(schema: Schema) {
  const parser = new MarkdownParser(schema, md, {
    blockquote: { block: "blockquote" },
    paragraph: { block: "paragraph" },
    heading: { block: "heading", getAttrs: (t) => ({ level: +t.tag.slice(1) }) },
    bullet_list: { block: "bulletList", getAttrs: (_, all, i) => ({ tight: isTight(all, i) }) },
    ordered_list: { block: "orderedList", getAttrs: (t, all, i) => ({ start: +(t.attrGet("start") ?? 1), tight: isTight(all, i) }) },
    list_item: { block: "listItem" },
    task_list: { block: "taskList", getAttrs: (_, all, i) => ({ tight: isTight(all, i) }) },
    task_item: { block: "taskItem", getAttrs: (t) => t.meta },
    code_block: { block: "codeBlock", noCloseToken: true },
    fence: { block: "codeBlock", getAttrs: (t) => ({ language: t.info.trim() || null }), noCloseToken: true },
    hr: { node: "horizontalRule" },
    hardbreak: { node: "hardBreak" },
    table: { block: "table" },
    thead: { ignore: true },
    tbody: { ignore: true },
    tr: { block: "tableRow" },
    th: { block: "tableHeader", getAttrs: align },
    td: { block: "tableCell", getAttrs: align },
    em: { mark: "italic" },
    strong: { mark: "bold" },
    s: { mark: "strike" },
    link: { mark: "link", getAttrs: (t) => ({ href: t.attrGet("href"), title: t.attrGet("title") || null }) },
    code_inline: { mark: "code", noCloseToken: true },
  });
  // Cells hold a paragraph in the editor but bare text in Markdown.
  const handlers = (parser as unknown as { tokenHandlers: Record<string, (s: never, ...a: never[]) => void> }).tokenHandlers;
  for (const cell of ["th", "td"]) {
    const [open, close] = [handlers[`${cell}_open`], handlers[`${cell}_close`]];
    handlers[`${cell}_open`] = (s, ...a) => (open(s, ...a), handlers.paragraph_open(s, ...a));
    handlers[`${cell}_close`] = (s, ...a) => (handlers.paragraph_close(s, ...a), close(s, ...a));
  }
  return parser;
}

const EXTRA = /<(?=[a-z/!?])|&(?=#?\w+;)/gi;
const href = (url: string) => {
  const safe = url.replace(/&(?=#?\w+;)|[\\<>]/g, "\\$&");
  return /[\s()<>]/.test(url) || !url ? `<${safe}>` : safe;
};

/** `strict` escapes all punctuation: the fallback when the lighter escaping doesn't read back the same. */
function serializerFor(strict: boolean) {
  const inline = (parent: Node) => parent.type.name === "heading" || parent.type.spec.tableRole;
  const cell = (node: Node): string =>
    serializer.serialize(node).trim().replace(/\\\n/g, " ").replace(/\|/g, "\\|");
  const serializer: MarkdownSerializer = new MarkdownSerializer(
    {
      text(state, node, _parent, index) {
        const text = index === 0 ? node.text!.replace(/^[ \t]+/, "") : node.text!;
        if (strict) state.text(text.replace(/[!-/:-@[-`{}~]/g, "\\$&"), false);
        else state.text(text);
      },
      paragraph(state, node) {
        state.renderInline(node);
        state.closeBlock(node);
      },
      heading(state, node) {
        state.write("#".repeat(node.attrs.level) + " ");
        state.renderInline(node, false);
        state.closeBlock(node);
      },
      hardBreak(state, node, parent, index) {
        for (let i = index + 1; i < parent.childCount; i++)
          if (parent.child(i).type !== node.type) return state.write(inline(parent) ? " " : "\\\n");
      },
      blockquote(state, node) {
        state.wrapBlock("> ", null, node, () => state.renderContent(node));
      },
      bulletList: (state, node) => state.renderList(node, "  ", () => "- "),
      orderedList(state, node) {
        const start: number = node.attrs.start ?? 1;
        state.renderList(node, " ".repeat(String(start + node.childCount - 1).length + 2), (i) => `${start + i}. `);
      },
      listItem: (state, node) => state.renderContent(node),
      taskList: (state, node) => state.renderList(node, "  ", () => "- "),
      taskItem(state, node) {
        state.write(`[${node.attrs.checked ? "x" : " "}] `);
        state.renderContent(node);
      },
      codeBlock(state, node) {
        const longest = Math.max(2, ...(node.textContent.match(/`+/g) ?? []).map((t) => t.length));
        const fence = "`".repeat(longest + 1);
        state.write(`${fence}${node.attrs.language ?? ""}\n`);
        state.text(node.textContent, false);
        state.write("\n");
        state.write(fence);
        state.closeBlock(node);
      },
      horizontalRule(state, node) {
        state.write("---");
        state.closeBlock(node);
      },
      table(state, node) {
        const row = (cells: string[]) => `| ${cells.join(" | ")} |`;
        const width = Math.max(...node.children.map((r) => r.childCount));
        node.children.forEach((r, i) => {
          const cells = Array.from({ length: width }, (_, c) => (c < r.childCount ? cell(r.child(c)) : ""));
          if (i > 0) state.ensureNewLine();
          state.write(row(cells));
          if (i > 0) return;
          state.ensureNewLine();
          const rule: Record<string, string> = { left: ":--", center: ":-:", right: "--:" };
          state.write(row(cells.map((_, c) => rule[r.maybeChild(c)?.attrs.align] ?? "---")));
        });
        state.closeBlock(node);
      },
      rawBlock(state, node) {
        state.text(node.attrs.text, false);
        state.closeBlock(node);
      },
    },
    {
      italic: { open: "*", close: "*", mixable: true, expelEnclosingWhitespace: true },
      bold: { open: "**", close: "**", mixable: true, expelEnclosingWhitespace: true },
      strike: { open: "~~", close: "~~", mixable: true, expelEnclosingWhitespace: true },
      link: {
        open: "[",
        close: (_s: MarkdownSerializerState, mark) =>
          `](${href(mark.attrs.href)}${mark.attrs.title ? ` "${mark.attrs.title.replace(/[\\"]|&(?=#?\w+;)/g, "\\$&")}"` : ""})`,
        mixable: true,
      },
      code: {
        open: (_s, _m, parent, index) => ticks(parent.child(index), ""),
        close: (_s, _m, parent, index) => ticks(parent.child(index - 1), "close"),
        escape: false,
      },
    },
    { escapeExtraCharacters: EXTRA, hardBreakNodeName: "hardBreak" },
  );
  return serializer;
}
/** Backticks around inline code: more than any run inside it, spaced where the code itself has them at an end. */
function ticks(node: Node, side: "" | "close") {
  const text = node.text ?? "";
  const runs = new Set((text.match(/`+/g) ?? []).map((t) => t.length));
  let n = 1;
  while (runs.has(n)) n++;
  const pad = /^`|`$|^ .*\S.* $/.test(text) ? " " : "";
  return side ? pad + "`".repeat(n) : "`".repeat(n) + pad;
}
const light = serializerFor(false);
const strict = serializerFor(true);

/** A body as read: its blocks as a document, the exact source of each, and the whitespace around them. */
export type Loaded = {
  doc: Node;
  src: string[];
  /** `gaps[i]` comes before block `i`; the last one ends the text. */
  gaps: string[];
  eol: string;
};

export function converter(schema: Schema) {
  const parser = parserFor(schema);
  const parse = (text: string, references: object) => parser.parse(text, { references: { ...references } });
  const same = (a: Node, b: Node) => JSON.stringify(a.toJSON()) === JSON.stringify(b.toJSON());

  /** One block written from the document alone. */
  const write = (block: Node, references: object = {}): string => {
    const doc = schema.topNodeType.create(null, block);
    const out = light.serialize(doc);
    if (block.type.name === "rawBlock" || same(parse(out, references), doc)) return out;
    const escaped = strict.serialize(doc);
    return same(parse(escaped, references), doc) ? escaped : out;
  };

  /**
   * Text the Markdown parser reads and drops without a trace: link definitions inside a quote or list, and
   * table cells beyond the header's columns.
   */
  const drops = (src: string, block: Node): boolean => {
    const env: NonNullable<Parameters<typeof md.parse>[1]> = {};
    md.parse(src, env);
    if (Object.keys(env.references ?? {}).length) return true;
    let table = false;
    block.descendants((n) => void (table ||= n.type.name === "tableRow"));
    const words = (text: string) => md.utils.unescapeAll(text).replace(/[^\p{L}\p{N}]/gu, "");
    return table && words(src) !== words(write(block));
  };

  /** The editor's form of one block's source, or a raw block if it can't say exactly the same. */
  const read = (src: string, references: object): Node => {
    try {
      const doc = parse(src, references);
      if (doc.childCount === 1 && doc.child(0).content.size + +doc.child(0).isAtom > 0 && same(parse(write(doc.child(0), references), references), doc) && !drops(src, doc.child(0))) {
        doc.check();
        return doc.child(0);
      }
    } catch {
      // A construct the editor has no equivalent for.
    }
    return schema.nodes.rawBlock.create({ text: src });
  };

  const load = (text: string): Loaded => {
    const lines = text.match(/[^\r\n]*(?:\r\n|\r|\n)|[^\r\n]+$/g) ?? [];
    const env: NonNullable<Parameters<typeof md.parse>[1]> = {};
    const src: string[] = [];
    const gaps = [""];
    const blocks: Node[] = [];
    const add = (from: number, to: number, raw: boolean) => {
      while (from < to && !lines[from].trim()) gaps[gaps.length - 1] += lines[from++];
      let end = to;
      while (end > from && !lines[end - 1].trim()) end--;
      if (end > from) {
        const whole = lines.slice(from, end).join("");
        const block = whole.replace(/[\r\n]+$/, "");
        src.push(block);
        blocks.push(raw ? schema.nodes.rawBlock.create({ text: block }) : read(block, env.references ?? {}));
        gaps.push(whole.slice(block.length));
      }
      gaps[gaps.length - 1] += lines.slice(end, to).join("");
    };
    let line = 0;
    for (const t of md.parse(text, env)) {
      if (t.level !== 0 || t.nesting < 0 || !t.map) continue;
      // Lines the parser read but reported no block for (link definitions) are kept raw.
      add(line, t.map[0], true);
      add(t.map[0], t.map[1], false);
      line = t.map[1];
    }
    add(line, lines.length, true);
    if (gaps.map((g, i) => g + (src[i] ?? "")).join("") !== text) throw new Error("the text could not be split into blocks");
    return {
      doc: schema.topNodeType.create(null, blocks.length ? blocks : schema.nodes.paragraph.create()),
      src,
      gaps,
      eol: text.includes("\r\n") ? "\r\n" : "\n",
    };
  };

  /** The document as Markdown. `originals` are the editor's own nodes for `from.src`, by position. */
  const save = (doc: Node, from: Loaded, originals: readonly Node[]): string => {
    const { src, gaps, eol } = from;
    const at = new Map(originals.slice(0, src.length).map((n, i) => [n, i]));
    const used = new Set<number>();
    const kids = doc.children.filter((n) => n.type.name !== "paragraph" || n.content.size > 0);
    if (!kids.length) return src.length ? "" : gaps[0];
    // Undo can rebuild a block as an equal but new node; it gets its own source back.
    const found = kids.map((n) => {
      let i = at.get(n) ?? -1;
      if (i < 0 || used.has(i)) i = originals.findIndex((o, k) => k < src.length && !used.has(k) && !doc.children.includes(o) && o.eq(n));
      if (i >= 0) used.add(i);
      return i;
    });
    let out = gaps[0];
    kids.forEach((n, k) => {
      const [i, before] = [found[k], k ? found[k - 1] : -1];
      const follows = k > 0 && before >= 0 && i === before + 1;
      if (k > 0) {
        const gap = follows ? gaps[i] : before >= 0 && before + 1 < src.length ? gaps[before + 1] : i > 0 ? gaps[i] : "";
        out += follows || (gap.match(/\r\n|\r|\n/g) ?? []).length > 1 ? gap : eol + eol;
      }
      // Source that only means the same where it stood: indented first lines, and a fence left open.
      const moved = /^\s/.test(src[i] ?? "") && k > 0 && !follows;
      const open = n.type.name === "codeBlock" && i === src.length - 1 && k < kids.length - 1;
      out += i >= 0 && !moved && !open ? src[i] : write(n).replace(/\n/g, eol);
    });
    return out + (src.length ? gaps[src.length] : "");
  };

  return { load, save, write };
}
export type Converter = ReturnType<typeof converter>;
