import type { KeyboardEvent } from "react";

/** For a dialog's `onKeyDown`: Tab goes round inside it. */
export function keepFocus(e: KeyboardEvent<HTMLElement>) {
  if (e.key !== "Tab") return;
  const all = [...e.currentTarget.querySelectorAll<HTMLElement>("button, input, select")];
  const next = all.indexOf(document.activeElement as HTMLElement) + (e.shiftKey ? -1 : 1);
  e.preventDefault();
  all[(next + all.length) % all.length]?.focus();
}
