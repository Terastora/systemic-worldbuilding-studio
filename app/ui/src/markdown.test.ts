import { getSchema } from "@tiptap/core";
import type { Node } from "@tiptap/pm/model";
import { expect, test } from "vitest";
import { converter, entityId, escapeLabel, extensions } from "./markdown";

const schema = getSchema(extensions);
const md = converter(schema);
const kinds = (text: string) => md.load(text).doc.children.map((n) => n.type.name);
const untouched = (text: string) => {
  const l = md.load(text);
  return md.save(l.doc, l, l.doc.children);
};
/** The text after replacing block `i` with `node` (or removing it). */
const edited = (text: string, i: number, node?: Node) => {
  const l = md.load(text);
  const kids = [...l.doc.children];
  kids.splice(i, 1, ...(node ? [node] : []));
  return md.save(schema.topNodeType.create(null, kids), l, l.doc.children);
};
const para = (text: string) => schema.nodes.paragraph.create(null, schema.text(text));

// Each is written the way the editor writes it, so it must survive both untouched and rewritten.
const golden: Record<string, string> = {
  paragraph: "Ilse rose to power.",
  headings: "# One",
  heading6: "###### Six",
  bold: "a **b** c",
  italic: "a *b* c",
  strike: "a ~~b~~ c",
  "nested marks": "***both*** and **bold *and italic***",
  code: "a `b*c` d",
  "code with backticks": "a ``b`c`` d",
  "code inside bold": "**a `b` c**",
  "entity link": "See [Saltmarch](swu://entity/0193-abc).",
  "embed link": "[Saltmarch](swu://entity/0193-abc?embed=card)",
  "scenario link": "[Flood](swu://scenario/1/event/2)",
  "formatted link": "[**Salt**marsh](swu://entity/1) and [`x`](swu://entity/2)",
  "bold around a link": "**see [it](swu://entity/1) now**",
  "web link": 'A [map](https://example.org/a_b?x=1&y=2 "Old \\"map\\"").',
  "bullet list": "- a\n- b",
  "loose list": "- a\n\n- b",
  "nested list": "- a\n  - b\n    1. c\n- d",
  "ordered list": "3. a\n4. b",
  "long ordered list": Array.from({ length: 11 }, (_, i) => `${i + 1}. item`).join("\n"),
  "task list": "- [x] done\n- [ ] open\n  - [ ] nested",
  quote: "> The sea took our walls.\n>\n> It will not have our word.",
  "quote with a list": "> - a\n> - b",
  rule: "---",
  fence: "```rust\nfn main() {}\n\n  `x`\n```",
  "fence holding a fence": "````\n```\nx\n```\n````",
  "hard break": "one\\\ntwo",
  table: "| Year | Event |\n| --- | --: |\n| 412 | [Crowned](swu://entity/1) |\n| 415 | a \\| b |",
  escapes: "1\\. not a list, \\*stars\\*, \\[brackets\\], a_b, \\<b>, \\&amp;",
  unicode: "Þórr 🜁 — “quoted”",
};
for (const [name, text] of Object.entries(golden)) {
  test(`golden: ${name}`, () => {
    expect(kinds(text)).not.toContain("rawBlock");
    expect(untouched(text)).toBe(text);
    expect(md.write(md.load(text).doc.child(0))).toBe(text);
  });
}

// Other spellings of supported constructs: never restyled unless their own block is edited.
const spellings: Record<string, string> = {
  "star list": "* a\n* b",
  "plus list, wide": "+   a\n+   b",
  setext: "Title\n=====\n\nSub\n---",
  underscores: "__bold__ and _it_",
  "closed heading": "## A ##",
  "soft wrapped": "one\ntwo\nthree",
  "indented code": "    code\n    more",
  "tilde fence": "~~~\nx\n~~~",
  "two-space break": "one  \ntwo",
  "star rule": "***",
  "lazy quote": "> a\nb",
  "ragged table": "a|b\n-|-\n1|2",
  autolink: "<https://example.org>",
  "tight blocks": "# A\ntext\n- list\n# B",
  "extra blank lines": "\n\na\n\n\n\nb\n   \n\n",
  "trailing newline": "a\n",
  crlf: "# A\r\n\r\ntext\r\nmore\r\n\r\n* x\r\n",
  "paren list": "1) a\n2) b",
  "empty item": "- a\n-\n- c",
  blank: "\n",
  empty: "",
  tabs: "-\ta\n\n\tb",
};
for (const [name, text] of Object.entries(spellings)) {
  test(`untouched: ${name}`, () => {
    expect(untouched(text)).toBe(text);
  });
}

const raw: Record<string, string> = {
  html: "<details>\n<summary>Key</summary>\n</details>",
  "inline html": "Press <kbd>K</kbd> now",
  image: "![Map](map.png)",
  "footnote definition with html": "[^1]: <b>x</b>",
  "link definition": '[salt]: swu://entity/1 "Salt"',
  "mixed task list": "- [ ] a\n- b",
  "table row with too many cells": "| a | b |\n| --- | --- |\n| 1 | 2 | lost |",
  "definition inside a quote": "> See [salt].\n>\n> [salt]: swu://entity/1",
  "definition inside a list": "- a\n\n  [x]: https://example.org",
  comment: "<!-- note\n\nstill -->",
};
for (const [name, text] of Object.entries(raw)) {
  test(`kept as written: ${name}`, () => {
    expect(kinds(text)).toEqual(["rawBlock"]);
    const around = `* before\n\n${text}\n\nafter  \nwrap`;
    expect(untouched(around)).toBe(around);
    expect(edited(around, 0, para("new"))).toBe(`new\n\n${text}\n\nafter  \nwrap`);
  });
}

test("footnotes_keep_their_text", () => {
  const text = "A claim[^1].\n\n[^1]: Source";
  expect(untouched(text)).toBe(text);
});

test("editing_one_block_leaves_every_other_byte", () => {
  const blocks = ["Title\n===", "* a\n* b", "[x][ref] text", "[ref]: swu://entity/1", "<div>\nx\n</div>", "    code", "a|b\n-|-\n1|2", "__last__"];
  const gaps = ["\n", "\n\n\n", "\n\n", "\n\n", "\n\n", "\n\n", "\n\n"];
  const join = (b: string[], g = gaps) => b.map((x, i) => x + (g[i] ?? "\n")).join("");
  const text = join(blocks);
  expect(untouched(text)).toBe(text);
  blocks.forEach((_, i) => {
    const want = [...blocks];
    want[i] = "new";
    const g = [...gaps];
    if (i <= 1) g[0] = "\n\n"; // a one-line gap would run the new paragraph into its neighbour
    // An indented block straight after new text is still its own block.
    if (i === 4) want[5] = "```\ncode\n```";
    expect(edited(text, i, para("new")), blocks[i]).toBe(join(want, g));
  });
});

test("an_edited_block_keeps_windows_line_endings", () => {
  expect(edited("a\r\n\r\nb\r\n", 1, md.load("- x\n- y").doc.child(0))).toBe("a\r\n\r\n- x\r\n- y\r\n");
});

test("undoing_an_edit_brings_back_the_original_bytes", () => {
  const text = "* a\n* b\n\ntext";
  const again = md.load(text);
  expect(edited(text, 0, again.doc.child(0))).toBe(text);
});

test("text_after_an_unclosed_fence_stays_out_of_the_code", () => {
  const l = md.load("a\n\n```\ncode");
  const out = md.save(schema.topNodeType.create(null, [...l.doc.children, para("after")]), l, l.doc.children);
  expect(out).toBe("a\n\n```\ncode\n```\n\nafter");
  expect(kinds(out)).toEqual(["paragraph", "codeBlock", "paragraph"]);
});

test("removed_and_repeated_blocks", () => {
  expect(edited("a\n\nb\n\nc\n", 1)).toBe("a\n\nc\n");
  expect(edited("a", 0)).toBe("");
  const l = md.load("* a\n\nb");
  const twice = schema.topNodeType.create(null, [l.doc.child(0), l.doc.child(1), l.doc.child(1)]);
  expect(md.save(twice, l, l.doc.children)).toBe("* a\n\nb\n\nb");
});

test("typed_text_is_never_read_as_markdown", () => {
  for (const text of ["# not a heading", "- not a list", "1. no", "1) no", "> no", "a <b>c</b>", "&copy; me", "[a](b)", "~~~", "---", "===", "```", "|a|b|", "C:\\new\\*x*", "a__b__", "<https://x.y>", "+ plus", "![x](y)", "    four spaces"]) {
    const out = md.write(para(text));
    const back = md.load(out).doc;
    expect(back.childCount, out).toBe(1);
    expect(back.child(0).toJSON(), out).toEqual(para(text.trimStart()).toJSON());
  }
});

test("addresses_and_labels", () => {
  expect(entityId("swu://entity/a-1?embed=card")).toBe("a-1");
  expect(entityId("swu://scenario/1")).toBeNull();
  expect(entityId("https://x.y")).toBeNull();
  for (const name of ["[x] *b* _c_", "a\\b", "`d` ~~e~~ f|g", "<i>", "&amp;", "Salt & Sea"])
    expect(md.load(`[${escapeLabel(name)}](swu://entity/1)`).doc.textContent).toBe(name);
  for (const url of ["swu://entity/1", "https://x.y/a(b)c", "https://x.y/a b", "https://x.y/?a=1&copy;=2", ""]) {
    const link = schema.nodes.paragraph.create(null, schema.text("t", [schema.marks.link.create({ href: url })]));
    expect(md.load(md.write(link)).doc.child(0).toJSON()).toEqual(link.toJSON());
  }
});
