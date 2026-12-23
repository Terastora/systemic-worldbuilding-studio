import { useEffect, useRef, useState } from "react";
import { pictureData } from "./api";
import { fill } from "./drawing";
import { usePicture } from "./pictures";
import { useTheme } from "./theme";

/** Fills its parent with the owner's picture, or a drawn map if it has none. `header`: the top of a page. Decoration only, so assistive technology skips it. */
export default function Terrain({ owner, seed, zoom = 250, header }: { owner: string; seed: string; zoom?: number; header?: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [theme] = useTheme();
  const sha = usePicture(owner);
  const [shaded, setShaded] = useState(true);
  useEffect(
    () =>
      fill(ref.current!, {
        seed,
        zoom,
        theme,
        how: header ? "header" : "card",
        picture: sha ? { sha, read: () => pictureData(owner) } : undefined,
        told: (shows) => setShaded(shows === "picture"),
      }),
    [owner, sha, seed, zoom, theme, header],
  );
  return (
    <>
      <canvas ref={ref} className="terrain" aria-hidden="true" />
      {sha && shaded && <span className="scrim" />}
    </>
  );
}
