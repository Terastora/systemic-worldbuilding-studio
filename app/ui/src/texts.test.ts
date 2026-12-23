import { expect, test } from "vitest";
import { parseAst } from "vite";
import { T } from "./texts";

/** Words live in texts.ts; those of the ready-made kinds stand beside their rules, and the guesses about wordings are grammar. */
const sources = import.meta.glob<string>(["./*.{ts,tsx}", "!./*.test.*", "!./*.d.ts", "!./testing.ts", "!./texts.ts", "!./readyKinds.ts", "!./kindWords.ts"], { query: "?raw", import: "default", eager: true });
const files = Object.keys(sources);
const source = (f: string) => sources[f];

type Node = { type: string; start: number; end: number; value?: unknown; name?: unknown } & Record<string, unknown>;
/** Attributes and properties whose text is for the browser, not for a reader. */
const CODE = new Set(["className", "style", "d", "accept", "seed", "owner"]);
/** Expressions whose value is one of their parts: `x ? "a" : "b"` in the page shows a or b. */
const PASSES = new Set(["JSXExpressionContainer", "ConditionalExpression", "LogicalExpression", "TemplateLiteral", "ParenthesizedExpression"]);
/** Names of keys, of errors from the core, of node types, of files and of styles: never shown. */
const NAMES = /^(Enter|Esc|Escape|Tab|Backspace|Delete|Home|End|Shift|Alt|Control|Meta|Dead|Process|Space|Unidentified|AltGraph|Arrow\w*|Db|Io|Universe\w*|EntryFilesChanged|NotFound|CanvasText|Canvas|Highlight|Ctrl(\+.*)?|(Alt|Shift)\+.*|A B C E I K U V X|0 0 |T|Files|Key|ContextMenu|Systemic|Created|the text could not be split into blocks)$/;

/** The words a file shows: text in the page, and strings that read like words rather than code. */
function words(file: string, text = source(file)): string[] {
  const found: string[] = [];
  const add = (n: Node, value: string, shown: boolean) => {
    const v = value.trim();
    if (!/\p{L}{2}/u.test(v) || (!shown && NAMES.test(v))) return;
    if (shown || /^\p{Lu}\p{Ll}|\p{L}{2,} \p{L}+/u.test(v)) found.push(`${file}:${text.slice(0, n.start).split("\n").length} ${v}`);
  };
  const walk = (n: Node, shown: boolean) => {
    if (n.type === "ImportDeclaration" || n.type.startsWith("TS")) {
      // Types hold no words, but `x as T` holds a value.
      if (n.expression) walk(n.expression as Node, shown);
      return;
    }
    if (n.type === "JSXAttribute" && CODE.has((n.name as Node).name as string)) return;
    if (n.type === "JSXText") return add(n, text.slice(n.start, n.end), true);
    if (n.type === "Literal" && typeof n.value === "string") return add(n, n.value, shown);
    if (n.type === "TemplateElement") return add(n, (n.value as { cooked: string }).cooked, shown);
    const label = n.type === "JSXAttribute" && /^(aria-label|title|placeholder|alt|label)$/.test((n.name as Node).name as string);
    for (const [key, child] of Object.entries(n)) {
      if (key === "parent") continue;
      const passed = shown && PASSES.has(n.type) && key !== "test" && key !== "left";
      for (const c of Array.isArray(child) ? child : [child])
        if (c && typeof c === "object" && "type" in c) walk(c as Node, label || passed || (/^JSX(Element|Fragment)$/.test(n.type) && (c as Node).type === "JSXExpressionContainer"));
    }
  };
  walk(parseAst(text, { lang: file.endsWith("x") ? "tsx" : "ts" }) as unknown as Node, false);
  return found;
}

test("every word the interface shows is in texts.ts", () => {
  expect(files.length).toBeGreaterThan(15);
  expect(files.flatMap((f) => words(f))).toEqual([]);
});

test("words are found however they get to the page", () => {
  const shown = ["<b>Delete</b>", '<b>{x ? "later" : "now"}</b>', '<b>{x && "later"}</b>', '<b aria-label={x ? "close" : "open"} />', "<b title={`${n} entries`} />", "<b>{`${n} entries`}</b>", 'say("Nothing here")'];
  for (const code of shown) expect(words("x.tsx", code), code).not.toEqual([]);
  for (const code of ['<b className="Big one" />', 'if (e.key === "Enter") go()', '<b>{x === "text" ? T.a : T.b}</b>', "<b>{T.a}</b>"]) expect(words("x.tsx", code), code).toEqual([]);
});

test("every text is used", () => {
  const all = files.map(source).join("\n");
  const used = (path: string) => new RegExp(`${path.replaceAll(".", "\\.")}\\b`).test(all);
  const paths = (o: object, at: string): string[] =>
    Object.entries(o).flatMap(([k, v]) => (used(`${at}.${k}`) && !new RegExp(`${at.replaceAll(".", "\\.")}\\.${k}\\.`).test(all) ? [] : v && typeof v === "object" && !Array.isArray(v) ? paths(v, `${at}.${k}`) : used(`${at}.${k}`) ? [] : [`${at}.${k}`]));
  expect(paths(T, "T")).toEqual([]);
});
