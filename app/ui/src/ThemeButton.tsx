import { Moon, Sun } from "lucide-react";
import { useTheme } from "./theme";

/** One per screen; the choice itself lives in local storage, so screens share it. */
export default function ThemeButton() {
  const [theme, toggle] = useTheme();
  const next = theme === "dark" ? "Light mode" : "Dark mode";
  return (
    <button type="button" className="ghost icon" aria-label={next} title={next} onClick={toggle}>
      {theme === "dark" ? <Sun size={16} aria-hidden="true" /> : <Moon size={16} aria-hidden="true" />}
    </button>
  );
}
