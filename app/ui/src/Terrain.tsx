import { useEffect, useRef } from "react";
import { pictureData } from "./api";
import { drawTerrain, PALETTES } from "./drawTerrain";
import { usePicture } from "./pictures";
import { scaled } from "./Print";
import { useTheme } from "./theme";

/** Fills its parent with the owner's picture, or a drawn map if it has none. Decoration only, so assistive technology skips it. */
export default function Terrain({ owner, seed, zoom = 250 }: { owner: string; seed: string; zoom?: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [theme] = useTheme();
  const picture = usePicture(owner);
  useEffect(() => {
    const canvas = ref.current!;
    if (typeof IntersectionObserver === "undefined") return; // The test browser has no layout to draw for.
    let shown = false;
    let live = true;
    let drawn = "";
    const drawMap = (w: number, h: number, ratio: number) => {
      canvas.width = w;
      canvas.height = h;
      canvas.getContext("2d")?.putImageData(new ImageData(drawTerrain(seed, w, h, zoom, PALETTES[theme], ratio), w, h), 0, 0);
    };
    const drawPicture = async (w: number, h: number) => {
      const image = await createImageBitmap(new Blob([await pictureData(owner)]));
      if (live && drawn === `${w}x${h}`) {
        const scale = Math.max(w / image.width, h / image.height);
        const [iw, ih] = [Math.round(image.width * scale), Math.round(image.height * scale)];
        await scaled(image, [iw, ih], (sharp) => {
          if (!live || drawn !== `${w}x${h}`) return;
          canvas.width = w;
          canvas.height = h;
          const pen = canvas.getContext("2d")!;
          pen.imageSmoothingQuality = "high";
          // Cropped to fit, keeping more of the top: that is where faces and skylines are.
          pen.drawImage(sharp, Math.round((w - iw) / 2), Math.round((h - ih) * 0.35), iw, ih);
        });
      }
      image.close();
    };
    const draw = () => {
      // More pixels than this only cost time for a map, which is soft; a picture gets all the screen has.
      const ratio = Math.min(window.devicePixelRatio || 1, picture ? Infinity : 1.5);
      const [w, h] = [Math.round(canvas.clientWidth * ratio), Math.round(canvas.clientHeight * ratio)];
      if (!shown || !w || !h || drawn === `${w}x${h}`) return;
      drawn = `${w}x${h}`;
      // A picture that can't be read (its file is gone, say) leaves the map.
      if (picture) drawPicture(w, h).catch(() => live && drawMap(w, h, ratio));
      else drawMap(w, h, ratio);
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
      live = false;
      seen.disconnect();
      sized.disconnect();
      clearTimeout(settle);
    };
  }, [owner, picture, seed, zoom, theme]);
  return (
    <>
      <canvas ref={ref} className="terrain" aria-hidden="true" />
      {picture && <span className="scrim" />}
    </>
  );
}
