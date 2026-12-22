import { useEffect, useSyncExternalStore } from "react";

export type Theme = "dark" | "light";
const KEY = "sws.theme";
const listeners = new Set<() => void>();

/** Dark unless the author chose light; the choice is kept in the app's local storage (never leaves the machine). */
export function storedTheme(): Theme {
  return localStorage.getItem(KEY) === "light" ? "light" : "dark";
}

function toggle() {
  localStorage.setItem(KEY, storedTheme() === "dark" ? "light" : "dark");
  listeners.forEach((changed) => changed());
}

/** The theme, shared by everything on screen: the drawn maps change with the button. */
export function useTheme(): [Theme, () => void] {
  const theme = useSyncExternalStore((changed) => {
    listeners.add(changed);
    return () => void listeners.delete(changed);
  }, storedTheme);
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);
  return [theme, toggle];
}
