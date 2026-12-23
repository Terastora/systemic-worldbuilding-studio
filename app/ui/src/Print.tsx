import { useEffect, useRef, useState } from "react";
import { assetData } from "./api";
import { fill } from "./drawing";
import { T } from "./texts";
import { useTheme } from "./theme";

/** A stored picture, cropped to fill its parent; a small one stands on a drawn map. Drawn only near the view. Says nothing: what holds it has the name. */
export default function Print({ sha }: { sha: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [theme] = useTheme();
  const [bad, setBad] = useState(false);
  useEffect(() => {
    setBad(false);
    return fill(ref.current!, { seed: sha, zoom: 110, theme, how: "tile", picture: { sha, read: () => assetData(sha) }, list: true, told: (shows) => setBad(shows === "bad") });
  }, [sha, theme]);
  return (
    <>
      <canvas ref={ref} className="print" aria-hidden="true" />
      {bad && <span className="lost">{T.files.cannotShow}</span>}
    </>
  );
}
