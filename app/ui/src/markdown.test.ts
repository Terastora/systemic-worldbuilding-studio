import { getSchema } from "@tiptap/core";
import type { Node } from "@tiptap/pm/model";
import { expect, test } from "vitest";
import { converter, entityId, escapeLabel, extensions, smallExtensions } from "./markdown";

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
  "empty fence": "```\n```",
  "crlf html": "<div>\r\nx\r\n</div>\r\n\r\na\r\n",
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

test("footnotes_and_alerts_keep_their_meaning_when_edited", () => {
  // "Source" alone would also read as a link definition; it must stay a footnote.
  for (const note of ["[^1]: Source", "[^1]: A longer *source*"]) {
    const text = `A claim[^1].\n\n${note}`;
    expect(untouched(text)).toBe(text);
    expect(md.write(md.load(text).doc.child(0))).toBe("A claim[^1].");
    expect(md.write(md.load(text).doc.child(1))).toBe(note);
  }
  expect(kinds("> [!NOTE]\n> Careful")).toEqual(["rawBlock"]);
});

test("a_table_row_with_too_many_cells_widens_the_table", () => {
  const text = "Year|Event\n-|-\n412|Flood|and \\| more|\n| 413 |";
  const { doc } = md.load(text);
  expect(kinds(text)).toEqual(["table"]);
  expect(doc.textContent).toBe("YearEvent412Floodand | more413");
  expect(untouched(text)).toBe(text);
  expect(md.write(doc.child(0))).toBe("| Year | Event |  |\n| --- | --- | --- |\n| 412 | Flood | and \\| more |\n| 413 |  |  |");
});

test("typed_checkbox_text_in_a_bullet_list_can_always_be_written", () => {
  const { bulletList, listItem } = schema.nodes;
  const list = (...items: string[]) => bulletList.create(null, items.map((t) => listItem.create(null, para(t))));
  for (const node of [list("milk", "[ ] todo"), list("[ ] todo", "milk"), list("[x] a", "[ ] b")]) {
    const back = md.load(md.write(node)).doc;
    expect(back.child(0).toJSON()).toEqual(node.toJSON());
  }
});

test("formatting_beside_punctuation_keeps_the_text_exact", () => {
  const { bold, italic, strike } = schema.marks;
  const line = (...parts: [string, ...(typeof bold)[]][]) => schema.nodes.paragraph.create(null, parts.map(([t, ...m]) => schema.text(t, m.map((x) => x.create()))));
  for (const node of [
    line(["The "], ["(old)", bold], ["town"]),
    line(["王"], ["「海」", bold], ["は"]),
    line(["Stop!", italic], ["Now", bold]),
    line(["a"], ["b", italic], ["c", bold, italic], ["d", bold], ["e"]),
    line(["x"], ["!y!", strike], ["z"]),
  ]) {
    const back = md.load(md.write(node)).doc;
    expect(back.child(0).toJSON(), md.write(node)).toEqual(node.toJSON());
  }
  // Ordinary formatting stays plain Markdown.
  expect(md.write(line(["a "], ["b", bold], [" c"]))).toBe("a **b** c");
});

test("text_ending_in_a_space_is_still_escaped", () => {
  const brk = schema.nodes.hardBreak.create();
  const node = schema.nodes.paragraph.create(null, [schema.text("x"), brk, schema.text("- one ")]);
  expect(md.load(md.write(node)).doc.child(0).childCount).toBe(3);
  expect(kinds(md.write(para("1) no ")))).toEqual(["paragraph"]);
});

test("an_edited_list_keeps_its_marker_and_stays_apart_from_the_next", () => {
  for (const [a, b] of [["* a\n* b", "- c\n- d"], ["1. a", "1) b"], ["+ [ ] a", "- [ ] b"]]) {
    const text = `${a}\n\n${b}`;
    const l = md.load(text);
    const [first, second] = l.doc.children;
    const longer = first.copy(first.content.append(first.content));
    const out = md.save(schema.topNodeType.create(null, [longer, second]), l, l.doc.children);
    expect(kinds(out), out).toEqual([first.type.name, second.type.name]);
    expect(out.endsWith(b)).toBe(true);
  }
});

test("raw_blocks_keep_windows_line_endings_when_a_neighbour_changes", () => {
  const html = "  <div>\r\n  x\r\n  </div>";
  expect(edited(`a\r\n\r\n${html}\r\n`, 0, para("b"))).toBe(`b\r\n\r\n${html}\r\n`);
});

test("an_empty_line_in_a_quote_does_not_add_backslashes", () => {
  const quote = schema.nodes.blockquote.create(null, [para("Hello, it's me (Ilse-Varn)."), schema.nodes.paragraph.create()]);
  expect(md.write(quote).split("\n")[0]).toBe("> Hello, it's me (Ilse-Varn).");
});

/** Random documents from awkward pieces, the same ones every run. */
test("random_documents_survive_untouched_and_rewritten", () => {
  let seed = 20;
  const rnd = (n: number) => (seed = (seed * 48271) % 2147483647) % n;
  const bits = ["a", "word", " ", "  ", "\n", "*", "**", "_", "~~", "`", "[", "]", "(", ")", "!", "<", ">", "&amp;", "\\", "|", "-", "+", "1.", "2)", "#", ":", "é", "海", "「", "[x](swu://entity/1)", "**b**", "*i*", "~~s~~", "`c`", "[ ] ", "[x] ", "[^1]", "<b>", "\n\n", "\n- ", "\n  - ", "\n* ", "\n> ", "\n1. ", "\n    ", "\n```\n", "\n| a | b |\n| - | - |\n| ", "\n[r]: swu://entity/2\n", "[r]", "\r\n", "\t"];
  for (let i = 0; i < 4000; i++) {
    const text = Array.from({ length: 1 + rnd(14) }, () => bits[rnd(bits.length)]).join("");
    const l = md.load(text);
    expect(md.save(l.doc, l, l.doc.children)).toBe(text);
    for (const node of l.doc.children) {
      if (node.type.name === "rawBlock" || !node.content.size) continue;
      const out = md.write(node);
      const back = md.load(out).doc;
      const shown = (n: Node) => n.textBetween(0, n.content.size, "\n", "\n").replace(/\s+/g, " ").trim();
      expect([back.childCount, back.child(0).type.name, shown(back)], JSON.stringify([text, out])).toEqual([1, node.type.name, shown(node)]);
    }
  }
}, 60_000);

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

/** Random documents as an author could build them in the editor, whatever text they hold. */
test("anything_written_in_the_editor_reads_back_with_its_text", () => {
  let seed = 7;
  const rnd = (n: number) => (seed = (seed * 48271) % 2147483647) % n;
  const { nodes, marks } = schema;
  const words = ["a", "Salt", " ", "- ", "+ ", "* ", "# ", "1. ", "2) ", "> ", "[ ] ", "[x] ", "|", "`", "**", "_", "~~", "~", "\\", "<b>", "&amp;", "[a](b)", "[^1]", "[^1]: ", "!", "(old)", "「海」", "é", "---", "===", "```", ":", "https://x.y", "[", "]", "."];
  const line = () => {
    const parts = Array.from({ length: 1 + rnd(4) }, () => {
      const text = Array.from({ length: 1 + rnd(3) }, () => words[rnd(words.length)]).join("");
      const on = [marks.bold, marks.italic, marks.strike].filter(() => rnd(4) === 0).map((m) => m.create());
      if (rnd(8) === 0) on.push(marks.code.create());
      if (rnd(6) === 0) on.push(marks.link.create({ href: `swu://entity/${rnd(3)}` }));
      return schema.text(text, on);
    });
    // A blank first paragraph in a list item can't be written in Markdown: its text survives, its place doesn't.
    if (!parts.some((n) => n.text!.trim())) parts.push(schema.text("a"));
    if (rnd(8) === 0) parts.splice(1, 0, nodes.hardBreak.create() as never);
    return parts;
  };
  const p = () => nodes.paragraph.create(null, line());
  const block = (depth: number): Node => {
    const kids = (item: string) => Array.from({ length: 1 + rnd(3) }, () => nodes[item].create(null, depth && !rnd(3) ? [p(), block(depth - 1)] : p()));
    const kinds = [p, p, () => nodes.heading.create({ level: 1 + rnd(6) }, line().filter((n) => n.isText)), () => nodes.bulletList.create(null, kids("listItem")), () => nodes.orderedList.create({ start: rnd(12) }, kids("listItem")), () => nodes.taskList.create(null, kids("taskItem")), () => nodes.blockquote.create(null, depth ? [p(), block(depth - 1)] : p())];
    if (depth === 2 && !rnd(5)) {
      const row = (cell: string) => nodes.tableRow.create(null, [0, 1].map(() => nodes[cell].create(null, nodes.paragraph.create(null, line().filter((n) => n.isText)))));
      return nodes.table.create(null, [row("tableHeader"), row("tableCell")]);
    }
    return kinds[rnd(kinds.length)]();
  };
  const shown = (n: Node) => n.textBetween(0, n.content.size, "\n", "\n").replace(/\s+/g, "");
  for (let i = 0; i < 2500; i++) {
    const doc = schema.topNodeType.create(null, [p(), block(2), p()]);
    const out = md.save(doc, md.load(""), []);
    const back = md.load(out).doc;
    const text = back.children.map((n) => (n.type.name === "rawBlock" ? "RAW " + n.attrs.text : shown(n)));
    expect(text, out).toEqual(doc.children.map(shown));
  }
}, 60_000);

/** Several lines of a field, as written after `more` was typed at the end. */
const written = (text: string, more: string) => {
  const small = converter(getSchema(smallExtensions));
  const l = small.load(text);
  const last = l.doc.lastChild!;
  const end = last.type.name === "paragraph" ? last.copy(last.content.addToEnd(last.type.schema.text(more))) : last;
  return small.save(l.doc.copy(l.doc.content.replaceChild(l.doc.childCount - 1, end)), l, l.doc.children);
};

test("lines_typed_in_a_field_stay_lines_and_only_what_is_typed_changes", () => {
  for (const text of [
    "Born in Vail.\nKing from 1014.\nDied at sea.",
    "Born in Vail.\r\nDied at sea.",
    "5 * 3, a_b_c and [none]\n#1 no, <- this",
    "One\n\n\nTwo\nThree",
    "*Both*\nof [them](swu://entity/1)\nleft",
  ])
    expect(written(text, "!")).toBe(`${text}!`);
  const small = converter(getSchema(smallExtensions));
  expect(small.load("a\nb").doc.firstChild!.child(1).type.name).toBe("hardBreak");
  // The article reads it as Markdown does.
  expect(md.load("a\nb").doc.firstChild!.textContent).toBe("a b");
});

test("a_line_that_would_read_as_a_list_or_a_heading_stays_a_line", () => {
  const small = converter(getSchema(smallExtensions));
  const { paragraph, hardBreak } = small.load("x").doc.type.schema.nodes;
  for (const second of ["- b", "1. b", "# b", "---", "> b", "<b>"]) {
    const block = paragraph.create(null, [paragraph.schema.text("a"), hardBreak.create(), paragraph.schema.text(second)]);
    const again = small.load(small.write(block)).doc;
    expect(again.childCount).toBe(1);
    expect(again.firstChild!.eq(block)).toBe(true);
  }
  const two = paragraph.create(null, [paragraph.schema.text("a"), hardBreak.create(), hardBreak.create(), paragraph.schema.text("b")]);
  expect(small.load(small.write(two)).doc.firstChild!.eq(two)).toBe(true);
});

test("a_field_refuses_what_it_could_not_show_as_it_was_typed", () => {
  const small = converter(getSchema(smallExtensions));
  for (const text of [
    "Father: <unknown>, see notes", "Rank: <none>", "[1]: Annals", "- [ ] a\n- b", "# Title", "Title\n---", "> quote", "| a |\n| - |", "    four", "***", "```\nx",
    "![x](https://e.x/y.png)", `![x](swu://asset/${"a".repeat(64)})`, "12. May: crowned\n15. May: died",
  ])
    expect(() => small.load(text), text).toThrow();
  expect(() => small.load("12. a\n13. b")).not.toThrow();
});
