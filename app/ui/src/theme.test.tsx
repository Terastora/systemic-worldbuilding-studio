import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import App from "./App";
import ThemeButton from "./ThemeButton";
import { useTheme } from "./theme";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve([])) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

beforeEach(() => {
  localStorage.clear();
  delete document.documentElement.dataset.theme;
});
afterEach(cleanup);

test("defaults_to_dark", () => {
  render(<App />);
  expect(document.documentElement.dataset.theme).toBe("dark");
  expect(screen.getByRole("button", { name: "Light mode" })).toBeTruthy();
});

test("toggle_switches_and_is_remembered", () => {
  const first = render(<App />);
  fireEvent.click(screen.getByRole("button", { name: "Light mode" }));
  expect(document.documentElement.dataset.theme).toBe("light");
  expect(localStorage.getItem("sws.theme")).toBe("light");
  first.unmount();

  render(<App />);
  expect(document.documentElement.dataset.theme).toBe("light");
  fireEvent.click(screen.getByRole("button", { name: "Dark mode" }));
  expect(document.documentElement.dataset.theme).toBe("dark");
});

test("the_drawn_maps_follow_the_theme_button", () => {
  const Map = () => <p>{useTheme()[0]}</p>;
  render(
    <>
      <ThemeButton />
      <Map />
    </>,
  );
  expect(screen.getByText("dark")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Light mode" }));
  expect(screen.getByText("light")).toBeTruthy();
});
