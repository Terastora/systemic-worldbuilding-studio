// The pictures of the entries on a chart of ties (#22), as canvases to draw from.
import { useEffect, useState } from "react";
import type { Graph } from "./api";
import { square } from "./drawing";
import { usePictures } from "./pictures";

/** The largest a picture gets on the chart, in pixels of the page: the centre's, zoomed in. */
const PICTURE = 80;
/** Pictures that arrive within this many milliseconds are shown together: each showing draws the whole chart. */
const TOGETHER = 60;
type Read = { sha: string; canvas: HTMLCanvasElement };

/** By entry. `large`: the chart shows pictures at all; until it does, none is read. */
export function useChartPictures(graph: Graph | null, large: boolean): Map<string, HTMLCanvasElement> {
  const chosen = usePictures();
  const [read, setRead] = useState(new Map<string, Read>());
  const side = Math.ceil(PICTURE * (window.devicePixelRatio || 1));
  const wanted = graph?.nodes.flatMap(({ id }) => (chosen[`entry:${id}`] ? [`${id} ${chosen[`entry:${id}`]}`] : [])).join("|") ?? "";
  useEffect(() => {
    if (!large) return;
    let live = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const all = new Map(wanted ? wanted.split("|").map((x) => x.split(" ") as [string, string]) : []);
    // One that was changed or taken away goes at once; the others stay while they are read.
    const still = (old: Map<string, Read>) => [...old].filter(([id, r]) => all.get(id) === r.sha);
    setRead((old) => new Map(still(old)));
    let arrived: [string, Read][] = [];
    for (const [id, sha] of all)
      square(sha, side, () => live).then(
        (canvas) => {
          if (!live || !canvas) return;
          arrived.push([id, { sha, canvas }]);
          timer ??= setTimeout(() => {
            const now = arrived;
            [arrived, timer] = [[], undefined];
            setRead((old) => new Map([...old, ...now]));
          }, TOGETHER);
        },
        () => {}, // A damaged one: the mark stays, and the entry's page tells.
      );
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [wanted, side, large]);
  // Only what is chosen now: a change is drawn before the effect above has run.
  return new Map([...read].flatMap(([id, r]) => (chosen[`entry:${id}`] === r.sha ? [[id, r.canvas] as const] : [])));
}
