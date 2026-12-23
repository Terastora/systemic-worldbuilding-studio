// Markdown to the visual editor's document and back, without touching text the author didn't edit (#20,
// ADR-0015). A body is split into top-level blocks that remember their exact source; an edited block is
// written fresh, every other byte is kept. What the editor can't represent stays as a raw block.
import { Extension, Mark, mergeAttributes, Node as TipTapNode } from "@tiptap/core";
import { BulletList, ListItem, OrderedList, TaskItem, TaskList } from "@tiptap/extension-list";
import { Table, TableCell, TableHeader, TableRow } from "@tiptap/extension-table";
import { type Node, type Schema } from "@tiptap/pm/model";
import { Plugin, TextSelection } from "@tiptap/pm/state";
import { TableMap } from "@tiptap/pm/tables";
import StarterKit from "@tiptap/starter-kit";
import Code from "@tiptap/extension-code";
import MarkdownIt from "markdown-it";
import { MarkdownParser, MarkdownSerializer, type MarkdownSerializerState } from "prosemirror-markdown";
import { addressOf, Article, Picture, standingPictures } from "./placed";
import { afterTable } from "./placing";
import { T } from "./texts";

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
    ["span", {}, T.body.keptRaw],
    ["pre", {}, node.attrs.text],
  ],
});

/** Lists remember their spacing and marker: two lists in a row are only apart because their markers differ. */
const listStyle = (marker: string) => ({
  addAttributes(this: { parent?: () => object }) {
    return { ...this.parent?.(), tight: { default: true, rendered: false }, marker: { default: marker, rendered: false } };
  },
});

/**
 * Keeps every table a shape Markdown can hold, whatever was pasted, added or removed: the top row is the header, no
 * cell spans others, and a column has one alignment.
 */
const BLOCKS = "p, div, br, li, ul, ol, dl, dt, dd, h1, h2, h3, h4, h5, h6, blockquote, pre, section, article, hr, table, thead, tbody, tr, td, th";
const PlainTables = Extension.create({
  name: "plainTables",
  // Its paste handling comes before the table extension's.
  priority: 1000,
  addProseMirrorPlugins: () => {
    /** Whether what is being pasted holds a table. In a cell, plain lines arrive split into cells too. */
    let grid = false;
    return [new Plugin({
      props: {
        // Several lines in a pasted cell become one, instead of a cell each.
        transformPastedHTML(html) {
          grid = /<t[dh][\s>]/i.test(html);
          if (!grid) return html;
          const { body } = new DOMParser().parseFromString(html, "text/html");
          for (const e of body.querySelectorAll(`:is(td, th) :is(${BLOCKS})`)) e.replaceWith(...e.childNodes, " ");
          return body.innerHTML;
        },
        transformPastedText(text) {
          grid = false;
          return text;
        },
        // Lines pasted into a cell go into that cell, instead of replacing it and its neighbours.
        handlePaste(view, event, slice) {
          const rest = afterTable(view, slice);
          if (rest) {
            if (rest.size && !view.someProp("handlePaste", (f) => f(view, event, rest))) view.dispatch(view.state.tr.replaceSelection(rest).scrollIntoView());
            return true;
          }
          const { $from, from, to } = view.state.selection;
          if (grid || !(view.state.selection instanceof TextSelection) || !$from.node(-1)?.type.spec.tableRole) return false;
          const parts: Node[] = [];
          const space = () => parts.length && parts.push(view.state.schema.text(" "));
          slice.content.descendants((n) => {
            if (n.isTextblock || n.type.name === "hardBreak") space();
            if (n.type.name === "rawBlock") space(), parts.push(view.state.schema.text(n.attrs.text.replace(/\s+/g, " ")));
            if (n.isText) parts.push(n);
          });
          if (!parts.length) return false;
          view.dispatch(view.state.tr.replaceWith(from, to, parts).scrollIntoView());
          return true;
        },
      },
      appendTransaction(changes, _, { doc, tr, schema }) {
        if (!changes.some((c) => c.docChanged)) return null;
        const { tableHeader, tableCell } = schema.nodes;
        const tables: [Node, number][] = [];
        doc.descendants((node, pos) => {
          if (node.type.name === "table") tables.push([node, pos]);
        });
        // From the last one, so that a rebuilt table doesn't move the others.
        for (const [table, pos] of tables.reverse()) {
          const { map, width, height } = TableMap.get(table);
          const aligns = Array.from({ length: width }, (_, c) => {
            const column = Array.from({ length: height }, (_, r) => map[r * width + c]).filter((at) => at > 0);
            return column.map((at) => table.nodeAt(at)?.attrs.align).find(Boolean) ?? null;
          });
          let spans = false;
          table.descendants((n) => void (spans ||= n.attrs.colspan > 1 || n.attrs.rowspan > 1));
          if (spans) {
            const rows = Array.from({ length: height }, (_, r) =>
              table.child(Math.min(r, table.childCount - 1)).type.create(null, Array.from({ length: width }, (_, c) => {
                const at = map[r * width + c];
                // 0 is a place no cell covers; a merged cell's text goes in its first place.
                const first = at > 0 && map.indexOf(at) === r * width + c;
                return (r ? tableCell : tableHeader).create({ align: aligns[c] }, first ? table.nodeAt(at)!.content : schema.nodes.paragraph.create());
              })),
            );
            tr.replaceWith(pos, pos + table.nodeSize, table.type.create(table.attrs, rows));
            continue;
          }
          table.forEach((row, offset, r) =>
            row.forEach((cell, at, c) => {
              const type = r ? tableCell : tableHeader;
              const align = aligns[c];
              if (cell.type !== type || (cell.attrs.align ?? null) !== align) tr.setNodeMarkup(pos + 1 + offset + 1 + at, type, { ...cell.attrs, align });
            }),
          );
        }
        return tr.docChanged ? tr : null;
      },
    })];
  },
});

const kit = { link: false, underline: false, code: false, bulletList: false, orderedList: false, listItem: false } as const;
const words = [
  BulletList.extend(listStyle("-")),
  OrderedList.extend(listStyle(".")),
  TaskList.extend(listStyle("-")),
  ListItem,
  TaskItem.configure({ nested: true, a11y: { checkboxLabel: (node) => T.body.task(node.textContent) } }),
  // Code may sit inside other marks, innermost, as in Markdown.
  Code.extend({ excludes: "", priority: 1 }),
  Link,
];
export const extensions = [
  Article,
  Picture,
  StarterKit.configure({ ...kit, document: false }),
  ...words,
  RawBlock,
  // A Markdown table cell is one line of text.
  Table,
  PlainTables,
  TableRow,
  TableCell.extend({ content: "paragraph" }),
  TableHeader.extend({ content: "paragraph" }),
];

/** For several lines in a field: words and lists only. Its converter refuses a text with anything else. */
export const smallExtensions = [StarterKit.configure({ ...kit, heading: false, codeBlock: false, blockquote: false, horizontalRule: false }), ...words];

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
      // The source is checked too: `\\[ \\]` is the text "[ ]", not a checkbox.
      const [line, first] = [tokens[k + 2], tokens[k + 2]?.children?.[0]];
      const mark = /^\[[ xX]\]\s/;
      return line?.type === "inline" && mark.test(line.content) && first?.type === "text" && mark.test(first.content) ? first : undefined;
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
md.core.ruler.push("standing_pictures", standingPictures);

/** Where `line` goes to stand before the part of the text that holds place `at`, and what to write there. */
export function lineBefore(text: string, at: number, line: string): { from: number; insert: string } {
  const lines = text.split("\n");
  const blank = (i: number) => !lines[i]?.trim();
  let n = text.slice(0, at).split("\n").length - 1;
  // The words after it make code or a comment that isn't closed reach over the last empty line.
  const blocks = md.parse(`${text}\n\nx`, {}).flatMap(({ level, map, type }): [number, number][] => {
    if (level || !map) return [];
    let [from, end] = map;
    // The empty lines after a list are counted in; those in code that isn't closed belong to it.
    if (!/^(fence|html_block)$/.test(type)) while (end > from && blank(end - 1)) end--;
    return [[from, end]];
  });
  const block = blocks.find(([from, end]) => n >= from && n < end);
  if (block) n = block[0];
  // What belongs to no part is where links are defined, line by line.
  else while (n && !blank(n) && !blank(n - 1) && !blocks.some(([, end]) => end === n)) n--;
  const from = lines.slice(0, n).reduce((sum, l) => sum + l.length + 1, 0);
  return { from, insert: `${n && !blank(n - 1) ? "\n" : ""}${line}\n${blank(n) ? "" : "\n"}` };
}

const isTight = (tokens: Token[], i: number) => {
  while (tokens[++i]?.type.endsWith("_item_open"));
  return tokens[i]?.hidden ?? true;
};
const align = (t: Token) => ({ align: /text-align:\s*(\w+)/.exec(String(t.attrGet("style") ?? ""))?.[1] ?? null });

function parserFor(schema: Schema, small: boolean) {
  const all: ConstructorParameters<typeof MarkdownParser>[2] = {
    blockquote: { block: "blockquote" },
    paragraph: { block: "paragraph" },
    heading: { block: "heading", getAttrs: (t) => ({ level: +t.tag.slice(1) }) },
    bullet_list: { block: "bulletList", getAttrs: (t, all, i) => ({ tight: isTight(all, i), marker: t.markup }) },
    ordered_list: { block: "orderedList", getAttrs: (t, all, i) => ({ start: +(t.attrGet("start") ?? 1), tight: isTight(all, i), marker: t.markup }) },
    list_item: { block: "listItem" },
    task_list: { block: "taskList", getAttrs: (t, all, i) => ({ tight: isTight(all, i), marker: t.markup }) },
    task_item: { block: "taskItem", getAttrs: (t) => t.meta },
    code_block: { block: "codeBlock", noCloseToken: true },
    fence: { block: "codeBlock", getAttrs: (t) => ({ language: t.info.trim() || null }), noCloseToken: true },
    hr: { node: "horizontalRule" },
    picture: { node: "picture", getAttrs: (t) => t.meta },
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
    ...(small && { softbreak: { node: "hardBreak" } }),
  };
  const known = ({ block, node }: (typeof all)[string]) => [block, node].every((name) => !name || schema.nodes[name]);
  const parser = new MarkdownParser(schema, md, Object.fromEntries(Object.entries(all).filter(([, spec]) => known(spec))));
  if (small) return parser;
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

/** A link's or picture's title, with the space before it. */
const titled = (title: string) => (title ? ` "${title.replace(/[\\"]|&(?=#?\w+;)/g, "\\$&")}"` : "");
export const pictureMarkdown = ({ sha, alt, title }: { sha: string; alt: string; title: string }) => `![${alt}](${addressOf(sha)}${titled(title)})`;

const EMPHASIS = ["bold", "italic", "strike"];
/** A letter or digit as a character reference, which Markdown treats as punctuation beside a marker. */
const reference = (c: string) => `&#x${c.codePointAt(0)!.toString(16)};`;

/**
 * Fallbacks for when the plain form doesn't read back the same. `strict` escapes all punctuation. `apart` keeps
 * emphasis working against letters and punctuation, where Markdown would otherwise show the asterisks: the
 * letter outside a marker becomes a character reference, and italics use underscores. `lines`: a line break is written as
 * just that. `bare` escapes nothing.
 */
function serializerFor(strict: boolean, apart: boolean, lines = false, bare = false) {
  const inline = (parent: Node) => parent.type.name === "heading" || parent.type.spec.tableRole;
  const cell = (node: Node): string =>
    serializer.serialize(node).trim().replace(/\\\n/g, " ").replace(/\|/g, "\\|");
  const serializer: MarkdownSerializer = new MarkdownSerializer(
    {
      text(state, node, parent, index) {
        const starts = index === 0 || (lines && parent.child(index - 1).type.name === "hardBreak");
        const text = starts ? node.text!.replace(/^[ \t]+/, "") : node.text!;
        let out = bare ? text : strict ? text.replace(/[!-/:-@[-`{}~]/g, "\\$&") : state.esc(text, starts && !inline(parent));
        if (apart) {
          const marks = (n: Node | null) => (n?.marks ?? []).map((m) => m.type.name).filter((m) => EMPHASIS.includes(m));
          const [here, before, after] = [marks(node), marks(parent.maybeChild(index - 1)), marks(parent.maybeChild(index + 1))];
          const word = "[\\p{L}\\p{N}\\p{M}]";
          if (before.some((m) => !here.includes(m))) out = out.replace(new RegExp(`^${word}`, "u"), reference);
          if (after.some((m) => !here.includes(m))) out = out.replace(new RegExp(`${word}$`, "u"), reference);
        }
        state.text(out, false);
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
        const word = (i: number) => !!parent.maybeChild(i)?.text?.trim();
        if (lines && word(index - 1) && word(index + 1)) return state.write("\n");
        for (let i = index + 1; i < parent.childCount; i++)
          if (parent.child(i).isText && parent.child(i).text!.trim()) return state.write(inline(parent) ? " " : "\\\n");
      },
      blockquote(state, node) {
        state.wrapBlock("> ", null, node, () => state.renderContent(node));
      },
      bulletList: (state, node) => state.renderList(node, "  ", () => `${node.attrs.marker} `),
      orderedList(state, node) {
        // Only a list starting at 1 may follow a paragraph without a blank line.
        const open = state as unknown as { closed: Node | null; flushClose(size: number): void };
        if (node.attrs.start !== 1 && open.closed?.type.name === "paragraph") open.flushClose(2);
        const start: number = node.attrs.start ?? 1;
        state.renderList(node, " ".repeat(String(start + node.childCount - 1).length + 2), (i) => `${start + i}${node.attrs.marker} `);
      },
      listItem: (state, node) => state.renderContent(node),
      taskList: (state, node) => state.renderList(node, "  ", () => `${node.attrs.marker} `),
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
      picture(state, node) {
        state.write(pictureMarkdown(node.attrs as never));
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
      italic: { open: apart ? "_" : "*", close: apart ? "_" : "*", mixable: true, expelEnclosingWhitespace: true },
      bold: { open: "**", close: "**", mixable: true, expelEnclosingWhitespace: true },
      strike: { open: "~~", close: "~~", mixable: true, expelEnclosingWhitespace: true },
      link: {
        open: "[",
        close: (_s: MarkdownSerializerState, mark) =>
          `](${href(mark.attrs.href)}${titled(mark.attrs.title)})`,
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
/** From the most readable to the most defensive. */
const formsFor = (lines: boolean) => [serializerFor(false, false, lines), serializerFor(false, true, lines), serializerFor(true, false, lines), serializerFor(true, true, lines)];
const forms = formsFor(false);
const smallForms = [serializerFor(false, false, true, true), ...formsFor(true)];

/** A body as read: its blocks as a document, the exact source of each, and the whitespace around them. */
export type Loaded = {
  doc: Node;
  src: string[];
  /** `gaps[i]` comes before block `i`; the last one ends the text. */
  gaps: string[];
  eol: string;
};

/**
 * What a document says, for comparing: its structure and formatted text. Spaces at the ends of a line of text, the
 * formatting of spaces, and blank lines between list items are left out: Markdown can't always hold them.
 */
function meaning(node: Node): string {
  // Empty paragraphs inside a quote or list item are left out too: Markdown has none.
  const shown = node.type.name === "doc" || node.type.spec.tableRole ? node.children : node.children.filter((n) => n.type.name !== "paragraph" || n.content.size);
  if (!node.isTextblock) return JSON.stringify([node.type.name, { ...node.attrs, tight: null }, shown.map(meaning)]);
  const parts: [string, string][] = [];
  const add = (text: string, marks: string) => {
    const last = parts.at(-1);
    if (last && last[1] === marks) last[0] += text;
    else parts.push([text, marks]);
  };
  node.forEach((n) => {
    if (!n.isText) return add("\ufffc", "");
    const marks = JSON.stringify(n.marks.map((m) => [m.type.name, m.attrs]));
    if (node.type.spec.code) return add(n.text!, marks);
    for (const piece of n.text!.split(/(\s+)/)) if (piece) add(piece, piece.trim() ? marks : "");
  });
  if (!node.type.spec.code) {
    if (parts.length) parts[0][0] = parts[0][0].replace(/^\s+/, "");
    if (parts.length) parts.at(-1)![0] = parts.at(-1)![0].replace(/[\s\ufffc]+$/, "");
  }
  return JSON.stringify([node.type.name, node.attrs, parts.filter(([t]) => t)]);
}

/** A table whose rows have more cells than its header, given the missing header cells: Markdown would drop the rest. */
function widened(src: string): string {
  const lines = src.split(/\r\n|\r|\n/);
  const bare = (line: string) => line.trim().replace(/^\|/, "").replace(/(?<!\\)\|$/, "");
  const cells = (line: string) => bare(line).split(/(?<!\\)\|/).length;
  if (lines.length < 3 || !lines[0].includes("|") || !/^[\s|:-]+$/.test(lines[1]) || cells(lines[0]) !== cells(lines[1])) return src;
  const extra = Math.max(...lines.map(cells)) - cells(lines[0]);
  if (extra <= 0) return src;
  return [`|${bare(lines[0])}|${"  |".repeat(extra)}`, `|${bare(lines[1])}|${" --- |".repeat(extra)}`, ...lines.slice(2)].join("\n");
}

/** Whether a numbered list has other numbers than it would be shown with. */
function skips(tokens: Token[]): boolean {
  const next: number[] = [];
  return tokens.some((t) => {
    if (t.type === "ordered_list_open") next.push(+(t.attrGet("start") ?? 1));
    if (t.type === "ordered_list_close") next.pop();
    return t.type === "list_item_open" && !!t.info && +t.info !== next[next.length - 1]++;
  });
}

export function converter(schema: Schema) {
  const small = !schema.nodes.rawBlock;
  const parser = parserFor(schema, small);
  const raw = (text: string) => {
    if (small) throw new Error(); // The field shows its text plain.
    return schema.nodes.rawBlock.create({ text });
  };
  const parse = (text: string, references: object) => parser.parse(text, { references: { ...references } });
  const same = (text: string, references: object, doc: Node) => {
    try {
      return meaning(parse(text, references)) === meaning(doc);
    } catch {
      return false; // It would read back as something the editor can't represent.
    }
  };

  /** One block written from the document alone. */
  const write = (block: Node, references: object = {}): string => {
    const doc = schema.topNodeType.create(null, block);
    if (block.type.name === "rawBlock") return block.attrs.text;
    const written: string[] = [];
    for (const form of small ? smallForms : forms) {
      const out = form.serialize(doc);
      // Footnote marks are plain text to the editor, but other Markdown tools read them.
      const notes = out.replace(/\\\[\^([^\]\\\s]+)\\\]/g, "[^$1]");
      if (same(notes, references, doc)) return notes;
      if (same(out, references, doc)) return out;
      written.push(out);
    }
    // Markdown can't hold this exactly: at least keep the words.
    const text = (n: Node) => n.textBetween(0, n.content.size, " ", " ").replace(/\s+/g, "");
    const keeps = (out: string) => {
      try {
        return text(parse(out, references)) === text(doc);
      } catch {
        return false;
      }
    };
    return written.find(keeps) ?? written.at(-1)!;
  };

  /**
   * What the Markdown parser reads but the editor would lose without a trace: link definitions inside a quote or
   * list, table cells beyond the header's columns, and the first line that makes a quote an alert (`[!NOTE]`).
   */
  const drops = (src: string, block: Node): boolean => {
    const env: NonNullable<Parameters<typeof md.parse>[1]> = {};
    const tokens = md.parse(src, env);
    if (Object.keys(env.references ?? {}).length) return true;
    if (tokens.some((t, i) => t.type === "inline" && tokens[i - 2]?.type === "blockquote_open" && /^\[!\w+\]\s*(\n|$)/.test(t.content))) return true;
    let table = false;
    block.descendants((n) => void (table ||= n.type.name === "tableRow"));
    const words = (text: string) => md.utils.unescapeAll(text).replace(/[^\p{L}\p{N}]/gu, "");
    return table && words(src) !== words(write(block));
  };

  /** The editor's form of one block's source, or a raw block if it can't say exactly the same. */
  const read = (src: string, references: object): Node => {
    try {
      const doc = parse(widened(src), references);
      const block = doc.child(0);
      const filled = block.content.size > 0 || block.isAtom || block.type.name === "codeBlock";
      if (doc.childCount === 1 && filled && same(write(block, references), references, doc) && !drops(src, block)) {
        doc.check();
        return block;
      }
    } catch {
      // A construct the editor has no equivalent for.
    }
    return raw(src);
  };

  const load = (text: string): Loaded => {
    const lines = text.match(/[^\r\n]*(?:\r\n|\r|\n)|[^\r\n]+$/g) ?? [];
    const env: NonNullable<Parameters<typeof md.parse>[1]> = {};
    const src: string[] = [];
    const gaps = [""];
    const blocks: Node[] = [];
    const add = (from: number, to: number, asIs: boolean) => {
      while (from < to && !lines[from].trim()) gaps[gaps.length - 1] += lines[from++];
      let end = to;
      while (end > from && !lines[end - 1].trim()) end--;
      if (end > from) {
        const whole = lines.slice(from, end).join("");
        const block = whole.replace(/[\r\n]+$/, "");
        src.push(block);
        blocks.push(asIs ? raw(block) : read(block, env.references ?? {}));
        gaps.push(whole.slice(block.length));
      }
      gaps[gaps.length - 1] += lines.slice(end, to).join("");
    };
    let line = 0;
    const tokens = md.parse(text, env);
    if (small && skips(tokens)) raw(text);
    // `[^1]: Word` also has the shape of a link definition; it is a footnote.
    for (const label of Object.keys(env.references ?? {})) if (label.startsWith("^")) delete env.references![label];
    for (const t of tokens) {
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
    const present = new Set(doc.children);
    const kids = doc.children.filter((n) => n.type.name !== "paragraph" || n.content.size > 0);
    if (!kids.length) return src.length ? "" : gaps[0];
    // Undo can rebuild a block as an equal but new node; it gets its own source back.
    const found = kids.map((n) => {
      let i = at.get(n) ?? -1;
      if (i < 0 || used.has(i)) i = originals.findIndex((o, k) => k < src.length && !used.has(k) && !present.has(o) && o.eq(n));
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
      if (n.type.name === "rawBlock") out += n.attrs.text;
      else out += i >= 0 && !moved && !open ? src[i] : write(n).replace(/\n/g, eol);
    });
    return out + (src.length ? gaps[src.length] : "");
  };

  return { load, save, write };
}
export type Converter = ReturnType<typeof converter>;
