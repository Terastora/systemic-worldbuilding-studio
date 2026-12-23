import { ImagePlus, ImageUp, Map as MapIcon, Wallpaper } from "lucide-react";
import { Fragment, type ReactNode, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { clearPicture, errorMessage, listPictures, setPicture, useAsPicture as makePicture } from "./api";
import { named } from "./shown";
import { T } from "./texts";

/** Which picture each page and card shows, by owner: `start`, `dir:<folder>`, `universe`, `type:<id>`, `entry:<id>`; and which background a page has, by `background:` before that. */
let chosen: Record<string, string> = {};
const listeners = new Set<() => void>();
const show = (next: Record<string, string>) => {
  chosen = next;
  listeners.forEach((changed) => changed());
};
export const loadPictures = () => listPictures().then((all) => show(all ?? {}));

const listen = (changed: () => void) => {
  listeners.add(changed);
  return () => void listeners.delete(changed);
};
/** The picture's fingerprint, or undefined while the owner shows its drawn map. */
export const usePicture = (owner: string): string | undefined => useSyncExternalStore(listen, () => chosen[owner]);
/** The first of these owners that has a picture. */
export const useFirst = (owners: string[]): string | undefined => useSyncExternalStore(listen, () => owners.find((o) => chosen[o]));

export const backgroundOf = (owner: string) => `background:${owner}`;

export type Target = {
  owner: string;
  name: string;
  archived?: boolean;
  /** Has no picture to choose. */
  bare?: boolean;
  /** The menu's heading, where the name alone says too little. */
  title?: string;
  /** An entry's row among the folders: the folder it is in, "" for none. */
  filed?: string;
  /** The part of the sidebar a right-click on empty space was in. */
  within?: string;
  /** Stands on a chart of ties. */
  ties?: boolean;
  /** A tab in the strip of open pages: the page's id. */
  tab?: string;
  /** A relationship's line, or what found an entry on a chart of ties: its kind. */
  kind?: { id: string; name: string };
  /** A relationship's line: which, how it reads, whether it can be changed, and whether this timeline has its own version. */
  line?: { id: string; phrase: string; own: boolean; fixed: boolean };
};
export type MenuItem = { label: string; icon: ReactNode; keys?: string; disabled?: boolean; run: () => void };

/** Places where a right-click keeps its usual meaning (copy, paste, spelling). */
const TEXT = "input, textarea, select, [contenteditable=true], .body-source, .popup, .dialog-backdrop";

/**
 * One per screen: the right-click menu. For anything marked `data-picture`, or for the page's own background, it
 * lists what `items` gives (in groups), then its picture. The button offers only the page's picture. `reload`
 * changes when the list on screen does. With `typesOf`, pages have backgrounds: it gives an entry's type and those above
 * it, the nearest first, as far as they are known.
 */
export function PageMenu({
  page,
  items,
  typesOf,
  reload,
  onError,
}: {
  page: Target;
  items: (at: Target, isCard: boolean) => MenuItem[][];
  typesOf?: (at: Target) => { type_id: string; name: string }[];
  reload?: unknown;
  onError: (message: string | null) => void;
}) {
  const [menu, setMenu] = useState<(Target & { x: number; y: number; from: "card" | "page" | "button" }) | null>(null);
  const [busy, setBusy] = useState(false);
  // Read by the right-click handler, which is set up once.
  const pageRef = useRef(page);
  pageRef.current = page;
  /** Whose picture the file being picked becomes. */
  const target = useRef("");
  const file = useRef<HTMLInputElement>(null);
  const opener = useRef<HTMLElement | null>(null);
  const all = useSyncExternalStore(listen, () => chosen);

  const run = (action: () => Promise<unknown>) => {
    onError(null);
    setBusy(true);
    action()
      .then(loadPictures)
      .catch((err) => onError(errorMessage(err)))
      .finally(() => setBusy(false));
  };
  useEffect(() => {
    loadPictures().catch((err) => onError(errorMessage(err)));
  }, [reload]);
  useEffect(() => () => show({}), []);

  const openAt = (at: Target, from: "card" | "page" | "button", x: number, y: number) => {
    // A right-click while the menu is open must not make the menu itself the place to return to.
    if (!box.current) opener.current = document.activeElement as HTMLElement | null;
    setMenu({ ...at, from, x, y });
  };
  // Kept inside the window, whatever its length.
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (!menu || !box.current) return;
    const { width, height } = box.current.getBoundingClientRect();
    box.current.style.left = `${Math.max(8, Math.min(menu.x, window.innerWidth - width - 8))}px`;
    box.current.style.top = `${Math.max(8, Math.min(menu.y, window.innerHeight - height - 8))}px`;
  }, [menu]);
  useEffect(() => {
    const onMenu = (e: MouseEvent) => {
      const el = e.target as Element;
      const card = el.closest<HTMLElement>("[data-picture]");
      const text = el.closest(TEXT);
      if (card ? text && card.contains(text) && !text.contains(card) : text || !window.getSelection()?.isCollapsed) return;
      e.preventDefault();
      // The keyboard's menu key gives no pointer position.
      const at = el.getBoundingClientRect();
      const [x, y] = e.clientX || e.clientY ? [e.clientX, e.clientY] : [at.left + 16, at.top + 16];
      if (card) {
        const { picture, name, title, filed, kind, kindName, rel, phrase, tab } = card.dataset;
        const line = rel ? { id: rel, phrase: phrase!, own: "own" in card.dataset, fixed: "fixed" in card.dataset } : undefined;
        openAt({ line, filed, tab, ties: "ties" in card.dataset, owner: picture!, name: name!, title, kind: kind ? { id: kind, name: kindName! } : undefined, archived: "archived" in card.dataset, bare: "bare" in card.dataset }, "card", x, y);
      }
      else openAt({ ...pageRef.current, within: el.closest<HTMLElement>("[data-menu]")?.dataset.menu }, "page", x, y);
    };
    window.addEventListener("contextmenu", onMenu);
    return () => window.removeEventListener("contextmenu", onMenu);
  }, []);

  const close = () => {
    setMenu(null);
    opener.current?.focus();
  };
  const icon = { size: 15, "aria-hidden": true } as const;
  const choose = (owner: string) => () => {
    target.current = owner;
    file.current!.click();
  };
  /** What can be done with the background of `page`. `picture`: of whom it can be taken; `above`: the type whose background shows without it. */
  const background = (page: string, whom: string, picture?: string, above?: string): MenuItem[] => {
    const owner = backgroundOf(page);
    return [
      { label: all[owner] ? T.pictures.changeBackground(whom) : T.pictures.chooseBackground(whom), icon: <Wallpaper {...icon} />, disabled: busy, run: choose(owner) },
      ...(picture && picture !== all[owner] ? [{ label: T.pictures.asBackground(whom), icon: <ImageUp {...icon} />, disabled: busy, run: () => run(() => makePicture(owner, picture)) }] : []),
      ...(all[owner] ? [{ label: above ? T.pictures.backTo(above) : T.pictures.noBackground(whom), icon: <MapIcon {...icon} />, disabled: busy, run: () => run(() => clearPicture(owner)) }] : []),
    ];
  };
  const backgrounds = (at: Target): MenuItem[] => {
    if (at.owner === "universe") return background(at.owner, T.pictures.thisPage);
    if (at.owner.startsWith("type:")) return background(at.owner, T.pictures.allOf(named(at.name)), all[at.owner]);
    if (!at.owner.startsWith("entry:")) return [];
    const types = typesOf!(at);
    const from = types.find((t) => all[backgroundOf(`type:${t.type_id}`)]);
    return [
      ...background(at.owner, T.pictures.thisEntry, all[at.owner], from && named(from.name)),
      ...types.slice(0, 1).flatMap((t) => background(`type:${t.type_id}`, T.pictures.allOf(named(t.name)))),
    ];
  };
  const groups: MenuItem[][] = menu
    ? [
        ...(menu.from === "button" ? [] : items(menu, menu.from === "card")),
        menu.bare ? [] : [
          { label: all[menu.owner] ? T.pictures.change : T.pictures.choose, icon: <ImagePlus {...icon} />, disabled: busy, run: choose(menu.owner) },
          ...(all[menu.owner] ? [{ label: T.pictures.drawnMap, icon: <MapIcon {...icon} />, disabled: busy, run: () => run(() => clearPicture(menu.owner)) }] : []),
        ],
        menu.bare || !typesOf ? [] : backgrounds(menu),
      ].filter((group) => group.length > 0)
    : [];
  // Over a picture shown large, the menu must be inside that dialog to lie on top of it.
  const over = menu && document.querySelector("[aria-modal][data-picture]");
  const within = (list: ReactNode) => (over ? createPortal(list, over) : list);
  return (
    <>
      {!page.bare && <button
        type="button"
        className="ghost icon"
        aria-label={typesOf ? T.pictures.both : T.pictures.page}
        title={typesOf ? T.pictures.bothHow : T.pictures.pageHow}
        aria-haspopup="menu"
        aria-disabled={busy}
        onClick={(e) => {
          const at = e.currentTarget.getBoundingClientRect();
          openAt(page, "button", at.left, at.bottom + 6);
        }}
      >
        <ImagePlus size={16} aria-hidden="true" />
      </button>}
      <input
        ref={file}
        type="file"
        hidden
        aria-label={T.pictures.file}
        accept="image/png,image/jpeg,image/webp,image/gif"
        onChange={(e) => {
          const picked = e.target.files?.[0];
          e.target.value = "";
          if (picked) run(() => setPicture(target.current, picked));
        }}
      />
      {busy && <span role="status" className="sr-only">{T.pictures.saving}</span>}
      {menu && within(
        <div
          key={`${menu.owner} ${menu.x} ${menu.y}`}
          ref={box}
          role="menu"
          aria-label={menu.title ?? named(menu.name)}
          className="popup page-menu"
          style={{ left: menu.x, top: menu.y }}
          // WebKit doesn't focus a pressed button, so the press itself must not take the focus away.
          onMouseDown={(e) => e.preventDefault()}
          onBlur={(e) => !e.currentTarget.contains(e.relatedTarget) && setMenu(null)}
          onKeyDown={(e) => {
            if (e.key === "Escape" || e.key === "Tab") {
              e.preventDefault();
              close();
            }
            const all = [...e.currentTarget.querySelectorAll("button")];
            const at = all.indexOf(document.activeElement as HTMLButtonElement);
            const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: -1 }[e.key];
            if (to !== undefined) {
              e.preventDefault();
              all.at(to % all.length)!.focus();
            }
          }}
        >
          <small aria-hidden="true">{menu.title ?? named(menu.name)}</small>
          {groups.map((group, g) => (
            <Fragment key={group[0].label}>
              {g > 0 && <hr />}
              {group.map((item, i) => (
                <button
                  key={item.label}
                  type="button"
                  role="menuitem"
                  className="ghost"
                  autoFocus={g === 0 && i === 0}
                  aria-disabled={item.disabled}
                  onClick={() => {
                    if (item.disabled) return;
                    close();
                    item.run();
                  }}
                >
                  {item.icon} {item.label}
                  {item.keys && <kbd>{item.keys}</kbd>}
                </button>
              ))}
            </Fragment>
          ))}
        </div>,
      )}
    </>
  );
}
