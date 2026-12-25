import { useEffect, useRef, useState } from "react";
import { pictureData } from "./api";
import { fill } from "./drawing";
import { useFramed, usePicture } from "./pictures";
import { useTheme } from "./theme";

/** Fills its parent with the owner's picture, or a drawn map if it has none. `header`: the top of a page; `beside`: see `place`; `round`: a seal in a list. Decoration only, so assistive technology skips it. */
export default function Terrain({ owner, seed, zoom = 250, header, beside, round }: { owner: string; seed: string; zoom?: number; header?: boolean; beside?: number; round?: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [theme] = useTheme();
  const sha = usePicture(owner);
  const set = useFramed(owner, header ? "header" : round ? "round" : "card");
  const [shaded, setShaded] = useState(true);
  useEffect(
    () =>
      fill(ref.current!, {
        seed,
        zoom,
        theme,
        how: header ? "header" : round ? "round" : "card",
        set,
        beside,
        picture: sha ? { sha, read: () => pictureData(owner) } : undefined,
        told: (shows) => setShaded(shows === "picture"),
      }),
    [owner, sha, set, seed, zoom, theme, header, beside, round],
  );
  return (
    <>
      <canvas ref={ref} className={sha && shaded ? "terrain" : "terrain drawn"} aria-hidden="true" />
      {sha && shaded && <span className="scrim" />}
    </>
  );
}
