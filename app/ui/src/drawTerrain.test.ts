import { expect, test } from "vitest";
import { drawTerrain, PALETTES } from "./drawTerrain";

const draw = (seed: string, light = false) => drawTerrain(seed, 120, 60, 40, PALETTES[light ? "light" : "dark"]);

test("a_map_is_the_same_every_time_and_differs_between_entries", () => {
  expect(draw("salt")).toEqual(draw("salt"));
  expect(draw("salt")).not.toEqual(draw("ilse"));
  expect(draw("salt")).not.toEqual(draw("salt", true));
});

test("a_map_fills_its_area_with_land_sea_and_coast", () => {
  const pixels = drawTerrain("salt", 600, 200, 60, PALETTES.dark);
  expect(pixels.length).toBe(600 * 200 * 4);
  let [land, sea, coast] = [0, 0, 0];
  for (let i = 0; i < pixels.length; i += 4) {
    expect(pixels[i + 3]).toBe(255);
    if (pixels[i] > 200) coast++;
    else if (pixels[i + 1] > pixels[i + 2] - 8) land++;
    else sea++;
  }
  expect(Math.min(land, sea, coast)).toBeGreaterThan(300);
});
