// The pictures of the entries on a chart of ties (#22), as canvases to draw from.
import { useEffect, useState } from "react";
import type { Graph } from "./api";
import { type Framed, square } from "./drawing";
import { framedIn, useFramings, usePictures } from "./pictures";

/** The largest a picture gets on the chart, in pixels of the page: the centre's, zoomed in. */
const PICTURE = 80;
/** Pictures that arrive within this many milliseconds are shown together: each showing draws the whole chart. */
const TOGETHER = 60;
/** `look`: which picture it is, and where the author placed it. */
type Read = { look: string; canvas: HTMLCanvasElement };

/** By entry. `large`: the chart shows pictures at all; until it does, none is read. */
export function useChartPictures(graph: Graph | null, large: boolean): Map<string, HTMLCanvasElement> {
  const chosen = usePictures();
  const placed = useFramings();
  const look = (id: string) => {
    const sha = chosen[`entry:${id}`];
    return sha ? [sha, ...(framedIn(placed[`entry:${id}`], "round") ?? [])].join(",") : null;
  };
  const [read, setRead] = useState(new Map<string, Read>());
  const side = Math.ceil(PICTURE * (window.devicePixelRatio || 1));
  const wanted = graph?.nodes.flatMap(({ id }) => (look(id) ? [`${id} ${look(id)}`] : [])).join("|") ?? "";
  useEffect(() => {
    if (!large) return;
    let live = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const all = new Map(wanted ? wanted.split("|").map((x) => x.split(" ") as [string, string]) : []);
    // One that was changed or taken away goes at once; the others stay while they are read.
    const still = (old: Map<string, Read>) => [...old].filter(([id, r]) => all.get(id) === r.look);
    setRead((old) => new Map(still(old)));
    let arrived: [string, Read][] = [];
    for (const [id, now] of all) {
      const [sha, ...set] = now.split(",");
      square(sha, side, () => live, set.length ? (set.map(Number) as Framed) : undefined).then(
        (canvas) => {
          if (!live || !canvas) return;
          arrived.push([id, { look: now, canvas }]);
          timer ??= setTimeout(() => {
            const come = arrived;
            [arrived, timer] = [[], undefined];
            setRead((old) => new Map([...old, ...come]));
          }, TOGETHER);
        },
        () => {}, // A damaged one: the mark stays, and the entry's page tells.
      );
    }
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [wanted, side, large]);
  // Only what is chosen now: a change is drawn before the effect above has run.
  return new Map([...read].flatMap(([id, r]) => (look(id) === r.look ? [[id, r.canvas] as const] : [])));
}
