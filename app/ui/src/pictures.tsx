import { ImagePlus, Trash2 } from "lucide-react";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { clearPicture, errorMessage, listPictures, setPicture } from "./api";

/** Which picture each page and card shows, by owner: `start`, `dir:<folder>`, `universe`, `type:<id>`, `entry:<id>`. */
let chosen: Record<string, string> = {};
const listeners = new Set<() => void>();
const show = (next: Record<string, string>) => {
  chosen = next;
  listeners.forEach((changed) => changed());
};
const load = () => listPictures().then((all) => show(all ?? {}));

/** The picture's fingerprint, or undefined while the owner shows its drawn map. */
export const usePicture = (owner: string): string | undefined =>
  useSyncExternalStore(
    (changed) => {
      listeners.add(changed);
      return () => void listeners.delete(changed);
    },
    () => chosen[owner],
  );

/** Changes whenever any choice does. */
export const useAllPictures = () => useSyncExternalStore((changed) => (listeners.add(changed), () => void listeners.delete(changed)), () => chosen);

type Target = { owner: string; name: string };

/** Places where a right-click keeps its usual meaning (copy, paste, spelling). */
const TEXT = "input, textarea, select, .doc, .body-source, .popup, .dialog-backdrop, .sidebar, .details";

/**
 * One per screen. Right-clicking anything marked `data-picture`, or the page's own background, offers a picture
 * for it; the button does the same for the page. `reload` changes when the list on screen does.
 */
export function PictureMenu({ page, reload, onError }: { page: Target; reload?: unknown; onError: (message: string | null) => void }) {
  const [menu, setMenu] = useState<(Target & { x: number; y: number }) | null>(null);
  const [busy, setBusy] = useState(false);
  // Read by the right-click handler, which is set up once.
  const saving = useRef(false);
  const pageRef = useRef(page);
  pageRef.current = page;
  const target = useRef(page);
  const file = useRef<HTMLInputElement>(null);
  const opener = useRef<HTMLElement | null>(null);
  const set = usePicture(menu?.owner ?? "");

  const run = (action: () => Promise<unknown>) => {
    onError(null);
    saving.current = true;
    setBusy(true);
    action()
      .then(load)
      .catch((err) => onError(errorMessage(err)))
      .finally(() => {
        saving.current = false;
        setBusy(false);
      });
  };
  useEffect(() => {
    load().catch((err) => onError(errorMessage(err)));
  }, [reload]);
  useEffect(() => () => show({}), []);

  const openAt = (at: Target, x: number, y: number) => {
    if (saving.current) return;
    opener.current = document.activeElement as HTMLElement | null;
    setMenu({ ...at, x: Math.max(8, Math.min(x, window.innerWidth - 260)), y: Math.max(8, Math.min(y, window.innerHeight - 150)) });
  };
  useEffect(() => {
    const onMenu = (e: MouseEvent) => {
      const el = e.target as Element;
      const card = el.closest<HTMLElement>("[data-picture]");
      if (!card && (el.closest(TEXT) || !window.getSelection()?.isCollapsed)) return;
      e.preventDefault();
      // The keyboard's menu key gives no pointer position.
      const box = el.getBoundingClientRect();
      const [x, y] = e.clientX || e.clientY ? [e.clientX, e.clientY] : [box.left + 16, box.top + 16];
      openAt(card ? { owner: card.dataset.picture!, name: card.dataset.name! } : pageRef.current, x, y);
    };
    window.addEventListener("contextmenu", onMenu);
    return () => window.removeEventListener("contextmenu", onMenu);
  }, []);

  const close = () => {
    setMenu(null);
    opener.current?.focus();
  };
  return (
    <>
      <button
        type="button"
        className="ghost icon"
        aria-label="Page picture"
        title="Page picture (or right-click any card or background)"
        aria-haspopup="menu"
        aria-disabled={busy}
        onClick={(e) => {
          const box = e.currentTarget.getBoundingClientRect();
          openAt(page, box.left, box.bottom + 6);
        }}
      >
        <ImagePlus size={16} aria-hidden="true" />
      </button>
      <input
        ref={file}
        type="file"
        hidden
        aria-label="Picture file"
        accept="image/png,image/jpeg,image/webp,image/gif"
        onChange={(e) => {
          const picked = e.target.files?.[0];
          e.target.value = "";
          if (picked) run(() => setPicture(target.current.owner, picked));
        }}
      />
      {busy && <span role="status" className="sr-only">Saving the picture</span>}
      {menu && (
        <div
          key={`${menu.owner} ${menu.x} ${menu.y}`}
          role="menu"
          aria-label={`Picture for ${menu.name}`}
          className="popup picture-menu"
          style={{ left: menu.x, top: menu.y }}
          // WebKit doesn't focus a pressed button, so the press itself must not take the focus away.
          onMouseDown={(e) => e.preventDefault()}
          onBlur={(e) => !e.currentTarget.contains(e.relatedTarget) && setMenu(null)}
          onKeyDown={(e) => {
            if (e.key === "Escape" || e.key === "Tab") {
              e.preventDefault();
              close();
            }
            if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              const items = [...e.currentTarget.querySelectorAll("button")];
              items[(items.indexOf(document.activeElement as HTMLButtonElement) + 1) % items.length].focus();
            }
          }}
        >
          <small>{menu.name}</small>
          <button
            type="button"
            role="menuitem"
            className="ghost"
            autoFocus
            onClick={() => {
              target.current = menu;
              close();
              file.current!.click();
            }}
          >
            <ImagePlus size={15} aria-hidden="true" /> {set ? "Choose another picture…" : "Choose a picture…"}
          </button>
          {set && (
            <button
              type="button"
              role="menuitem"
              className="ghost"
              onClick={() => {
                close();
                run(() => clearPicture(menu.owner));
              }}
            >
              <Trash2 size={15} aria-hidden="true" /> Go back to the drawn map
            </button>
          )}
        </div>
      )}
    </>
  );
}
