import { useEffect, useRef } from "react";
import { drawTerrain, PALETTES } from "./drawTerrain";
import { useTheme } from "./theme";

/** A drawn map filling its parent. Decoration only, so assistive technology skips it. */
export default function Terrain({ seed, zoom = 250 }: { seed: string; zoom?: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [theme] = useTheme();
  useEffect(() => {
    const canvas = ref.current!;
    if (typeof IntersectionObserver === "undefined") return; // The test browser has no layout to draw for.
    let shown = false;
    let drawn = "";
    const draw = () => {
      // More pixels than this only cost time: the map is soft.
      const ratio = Math.min(window.devicePixelRatio || 1, 1.5);
      const [w, h] = [Math.round(canvas.clientWidth * ratio), Math.round(canvas.clientHeight * ratio)];
      if (!shown || !w || !h || drawn === `${w}x${h}`) return;
      drawn = `${w}x${h}`;
      canvas.width = w;
      canvas.height = h;
      canvas.getContext("2d")?.putImageData(new ImageData(drawTerrain(seed, w, h, zoom, PALETTES[theme], ratio), w, h), 0, 0);
    };
    // Long lists draw only the maps that are on screen.
    const seen = new IntersectionObserver((entries) => {
      shown = entries[entries.length - 1].isIntersecting;
      draw();
    });
    // While the window is being resized the old map stretches; it is redrawn once that settles.
    let settle: ReturnType<typeof setTimeout>;
    const sized = new ResizeObserver(() => {
      clearTimeout(settle);
      settle = setTimeout(draw, 100);
    });
    seen.observe(canvas);
    sized.observe(canvas);
    return () => {
      seen.disconnect();
      sized.disconnect();
      clearTimeout(settle);
    };
  }, [seed, zoom, theme]);
  return <canvas ref={ref} className="terrain" aria-hidden="true" />;
}
