import { getSchema } from "@tiptap/core";
import { expect, test } from "vitest";
import { converter, extensions, lineBefore } from "./markdown";
import { captionOf, lookOf, picturesIn, shaOf, withLook } from "./placed";

const schema = getSchema(extensions);
const md = converter(schema);
const A = "a".repeat(64);
const at = `swu://asset/${A}`;
const load = (text: string) => md.load(text);
const kinds = (text: string) => load(text).doc.children.map((n) => n.type.name);
const untouched = (text: string) => {
  const l = load(text);
  return md.save(l.doc, l, l.doc.children);
};
/** What the first block becomes in Markdown once `change` is made to it. */
const changed = (text: string, change: Record<string, string>) => {
  const l = load(text);
  const [first, ...rest] = l.doc.children;
  return md.save(schema.topNodeType.create(null, [first.type.create({ ...first.attrs, ...change }), ...rest]), l, l.doc.children);
};

test("a_picture_on_its_own_is_one_and_anything_else_stays_as_written", () => {
  expect(kinds(`One\n\n![Quay](${at} "right 40%")\n\nTwo`)).toEqual(["paragraph", "picture", "paragraph"]);
  expect(kinds(`![](${at})`)).toEqual(["picture"]);
  const kept = [`Here ![](${at}) it is`, `- ![](${at})`, `> ![](${at})`, "![](https://e.x/y.png)", "![](swu://asset/abc)", `![](${at}?x)`, `![](${at.toUpperCase()})`];
  for (const text of kept) expect(kinds(text), text).toEqual(["rawBlock"]);
});

test("every_way_of_writing_a_picture_survives_untouched", () => {
  const ways = [
    `![](${at})`,
    `![Quay](<${at}>   'right  40% and "more"')`,
    `  ![The *old*\nquay \\[1\\]](${at} (LEFT))`,
    `![Quay][q]\n\n[q]: ${at} "left"`,
    `a\n![Quay](${at})\n\nb`,
  ];
  for (const text of ways) for (const t of [text, `${text}\r\n\r\nend\r\n`]) expect(untouched(t)).toBe(t);
});

test("the_title_says_side_and_width_and_other_words_stay", () => {
  expect(lookOf("right 40%")).toEqual({ side: "right", width: 40 });
  expect(lookOf("")).toEqual({ side: "middle", width: 60 });
  expect(lookOf("Left")).toEqual({ side: "left", width: 40 });
  expect(lookOf("full 30%")).toEqual({ side: "full", width: 100 });
  expect(lookOf("a map, right 7%")).toEqual({ side: "right", width: 15 });
  expect(lookOf("900% leftover")).toEqual({ side: "middle", width: 100 });
  expect(withLook("", { side: "left", width: 35 })).toBe("left 35%");
  expect(withLook("a map, right 40% wide", { side: "left" })).toBe("a map, left 40% wide");
  expect(withLook("a map", { width: 50 })).toBe("50% a map");
  expect(withLook("full 30%", { side: "right" })).toBe("right 30%");
});

test("a_change_rewrites_only_what_it_is_about", () => {
  const text = `![The *old* quay](${at} "a \\"map\\" right 40%")\n\n*  odd   text*`;
  const title = load(text).doc.child(0).attrs.title;
  expect(changed(text, { title: withLook(title, { width: 55 }) })).toBe(`![The *old* quay](${at} "a \\"map\\" right 55%")\n\n*  odd   text*`);
  expect(changed(text, { alt: "New" })).toBe(`![New](${at} "a \\"map\\" right 40%")\n\n*  odd   text*`);
});

test("a_caption_reads_without_its_formatting", () => {
  expect(captionOf("The *old* `quay` \\[1\\] ")).toBe("The old quay [1] ");
  expect(captionOf("")).toBe("");
});

test("the_pictures_a_text_mentions", () => {
  expect([...picturesIn(`![](${at}) and ![](${at})`)]).toEqual([A]);
  expect(picturesIn("swu://asset/abc").size).toBe(0);
  expect(shaOf(at)).toBe(A);
});

test.each([
  ["a paragraph right under a line", "One\nTw|o", "PIC\n\nOne\nTwo"],
  ["code with a blank line", "One\n\n```\na\n\nb|\n```", "One\n\nPIC\n\n```\na\n\nb\n```"],
  ["code that isn't closed", "```\na\n\n|", "PIC\n\n```\na\n\n"],
  ["a comment that isn't closed", "<!-- a\n\n|", "PIC\n\n<!-- a\n\n"],
  ["the line after closed code", "```\na\n```\n|", "```\na\n```\n\nPIC\n"],
  ["a loose list", "- a\n\n- b|\n\n  c\n\nEnd", "PIC\n\n- a\n\n- b\n\n  c\n\nEnd"],
  ["a heading without blank lines", "# A\nte|xt\n# B", "# A\n\nPIC\n\ntext\n# B"],
  ["the empty line after a list", "- a\n|\nEnd", "- a\n\nPIC\n\nEnd"],
  ["the end", "One\n\n|", "One\n\nPIC\n"],
  ["nothing", "|", "PIC\n"],
  ["a link's definition", "# A\n[a]: x\n[b]: y|\n\n[a] [b]", "# A\n\nPIC\n\n[a]: x\n[b]: y\n\n[a] [b]"],
])("a_line_goes_before_the_whole_block_%s", (_, marked, wanted) => {
  const text = marked.replace("|", "");
  const { from, insert } = lineBefore(text, marked.indexOf("|"), "PIC");
  expect(text.slice(0, from) + insert + text.slice(from)).toBe(wanted);
});
