import { type KeyboardEvent, type RefObject, useEffect } from "react";

/** For a dialog's `onKeyDown`: Tab goes round inside it. */
export function keepFocus(e: KeyboardEvent<HTMLElement>) {
  if (e.key !== "Tab") return;
  const all = [...e.currentTarget.querySelectorAll<HTMLElement>("button, input, select, [tabindex='0']")];
  const at = all.indexOf(document.activeElement as HTMLElement);
  const next = at < 0 && e.shiftKey ? -1 : at + (e.shiftKey ? -1 : 1);
  e.preventDefault();
  all[(next + all.length) % all.length]?.focus();
}

/** A dialog's first focus; the page behind gets it back when the dialog closes. */
export function useDialogFocus(first: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    first.current?.focus();
    return () => before?.focus();
  }, []);
}
