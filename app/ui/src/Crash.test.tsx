import { render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import Crash from "./Crash";

test("a_screen_that_breaks_says_so_and_offers_to_reload", () => {
  const quiet = vi.spyOn(console, "error").mockImplementation(() => {});
  const Broken = () => {
    throw new Error("the text could not be split into blocks");
  };
  render(<Crash><Broken /></Crash>);
  expect(screen.getByRole("alert").textContent).toContain("Something went wrong on this page");
  expect(screen.getByRole("alert").textContent).not.toContain("split");
  expect(document.activeElement).toBe(screen.getByRole("button", { name: "Reload" }));
  quiet.mockRestore();
});
