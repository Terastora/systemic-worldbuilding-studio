import { useEffect, useState } from "react";

export type Theme = "dark" | "light";
const KEY = "sws.theme";

/** Dark unless the author chose light; the choice is kept in the app's local storage (never leaves the machine). */
export function storedTheme(): Theme {
  return localStorage.getItem(KEY) === "light" ? "light" : "dark";
}

export function useTheme(): [Theme, () => void] {
  const [theme, setTheme] = useState<Theme>(storedTheme);
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem(KEY, theme);
  }, [theme]);
  return [theme, () => setTheme((t) => (t === "dark" ? "light" : "dark"))];
}
