/** One line of the contents: a heading of the article, or a part of the page such as its pictures. */
export type Line = { key: string; text: string; depth: number; /** The line it stands under. */ parent: Line | null; part: boolean; el: HTMLElement };

/** Reads the contents from what the page shows, so that the two can't disagree. `worth`: enough of it for a list. */
export function readLines(root: HTMLElement): { lines: Line[]; worth: boolean } {
  const lines: Line[] = [];
  const times = new Map<string, number>();
  const above: { level: number; line: Line }[] = [];
  for (const el of root.querySelectorAll<HTMLElement>(".doc:not(.small) :is(h1, h2, h3, h4, h5, h6), [data-part]")) {
    const part = "part" in el.dataset;
    const text = (part ? el.getAttribute("aria-label") : el.textContent)?.trim();
    if (!text || el.closest("blockquote")) continue; // A quoted heading is part of what is quoted.
    const level = part ? 0 : Number(el.tagName[1]);
    while (above.length && above.at(-1)!.level >= level) above.pop();
    // Headings of the same name differ by which of them it is.
    const named = `${part}|${text}`;
    const nth = (times.get(named) ?? 0) + 1;
    times.set(named, nth);
    const line = { key: `${named}|${nth}`, text, depth: above.length, parent: above.at(-1)?.line ?? null, part, el };
    lines.push(line);
    above.push({ level, line });
  }
  // The parts alone count only where the text isn't there to be read.
  const noText = !root.querySelector(".doc:not(.small)") && root.querySelector(".body-source, .facts-sheet");
  return { lines, worth: lines.filter((l) => !l.part || noText).length >= 3 };
}
