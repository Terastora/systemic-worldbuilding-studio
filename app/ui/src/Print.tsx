import { useEffect, useRef, useState } from "react";
import { assetData } from "./api";
import { fill, type Framed } from "./drawing";
import { T } from "./texts";
import { useTheme } from "./theme";

/** A stored picture, cropped to fill its parent; a small one stands on the drawn map of `seed`. `set`: as the author placed it. Drawn only near the view. Says nothing: what holds it has the name. */
export default function Print({ sha, how = "tile", set, seed = sha }: { sha: string; how?: "tile" | "box"; set?: Framed; seed?: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [theme] = useTheme();
  const [bad, setBad] = useState(false);
  useEffect(() => {
    setBad(false);
    return fill(ref.current!, { seed, zoom: 110, theme, how, set, picture: { sha, read: () => assetData(sha) }, list: true, told: (shows) => setBad(shows === "bad") });
  }, [sha, theme, how, set?.join(" "), seed]);
  return (
    <>
      <canvas ref={ref} className="print" aria-hidden="true" />
      {bad && <span className="lost">{T.files.cannotShow}</span>}
    </>
  );
}
