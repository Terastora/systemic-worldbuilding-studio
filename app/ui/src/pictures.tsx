import { Move as MoveIcon, ImageOff, ImagePlus, ImageUp, Map as MapIcon, Undo2, Wallpaper } from "lucide-react";
import { Fragment, type ReactNode, type RefObject, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { AdjustCards, AdjustTop } from "./Adjust";
import { clearPicture, errorMessage, type Framing, listFramings, listPictures, setFraming, setPicture, useAsPicture as makePicture } from "./api";
import type { Framed } from "./drawing";
import { named } from "./shown";
import { T } from "./texts";

/** Which picture each page and card shows, by owner: `start`, `dir:<folder>`, `universe`, `type:<id>`, `entry:<id>`; and which background a page has, by `background:` before that, `null` for the drawn map chosen on purpose. */
let chosen: Record<string, string | null> = {};
/** How the author placed them, by owner. */
let framings: Record<string, Framing> = {};
const listeners = new Set<() => void>();
const show = (next: Record<string, string | null>, placed: Record<string, Framing>) => {
  chosen = next;
  framings = placed;
  listeners.forEach((changed) => changed());
};
export const loadPictures = () => Promise.all([listPictures(), listFramings()]).then(([all, placed]) => show(all ?? {}, placed ?? {}));

const listen = (changed: () => void) => {
  listeners.add(changed);
  return () => void listeners.delete(changed);
};
/** All of them, by owner; and how the author placed them. */
export const usePictures = () => useSyncExternalStore(listen, () => chosen);
export const useFramings = () => useSyncExternalStore(listen, () => framings);
/** The picture's fingerprint, or undefined while the owner shows its drawn map. */
export const usePicture = (owner: string): string | undefined => useSyncExternalStore(listen, () => chosen[owner] ?? undefined);
/** The places a picture stands in; see `Framing` in the core. */
export type Frame = "header" | "card" | "round" | "box";
/** Where the author put it there: its own position, or that of all but the top of a page. */
export const framedIn = (framing: Framing | undefined, frame: Frame): Framed | undefined => framing?.[frame] ?? (frame === "header" ? undefined : framing?.all);
/** The same for an owner's picture. The answer stays the same object while the numbers do. */
export function useFramed(owner: string, frame: Frame): Framed | undefined {
  const text = useSyncExternalStore(listen, () => framedIn(framings[owner], frame)?.join(" "));
  return useMemo(() => text?.split(" ").map(Number) as Framed | undefined, [text]);
}
/** The first of these owners that has a picture, or the drawn map chosen on purpose. */
export const useFirst = (owners: string[]): string | undefined => useSyncExternalStore(listen, () => owners.find((o) => chosen[o] !== undefined));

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
  line?: { id: string; phrase: string; own: boolean; fixed: boolean; /** Its dates as typed. */ from?: string; to?: string };
};
export type MenuItem = { label: string; icon: ReactNode; keys?: string; disabled?: boolean; run: () => void };

/** The size of the owner's card on the screen, or what it is about. */
function cardOf(owner: string): [number, number] {
  const cards = [...document.querySelectorAll<HTMLElement>(`[data-picture="${CSS.escape(owner)}"] .terrain`)].filter((c) => !c.closest(".seal") && c.offsetWidth);
  if (cards[0]) return [cards[0].offsetWidth, cards[0].offsetHeight];
  return owner.startsWith("entry:") ? [176, 96] : owner.startsWith("type:") ? [210, 200] : [600, 190];
}

/** A type's name inside a line of the menu. */
const short = (name: string) => (named(name).length > 32 ? `${named(name).slice(0, 31).replace(/\s+\S*$/, "")}…` : named(name));

/** Places where a right-click keeps its usual meaning (copy, paste, spelling). */
const TEXT = "input, textarea, select, [contenteditable=true], .body-source, .popup, .dialog-backdrop";

/**
 * One per screen: the right-click menu. For anything marked `data-picture`, or for the page's own background, it
 * lists what `items` gives (in groups), then its picture. The button offers only the page's picture. `reload`
 * changes when the list on screen does. With `typesOf`, pages have backgrounds: it gives an entry's type and those above
 * it, the nearest first, or undefined while they aren't known.
 */
export function PageMenu({
  page,
  items,
  typesOf,
  top: shown,
  actions,
  reload,
  onError,
}: {
  page: Target;
  items: (at: Target, isCard: boolean) => MenuItem[][];
  typesOf?: (at: Target) => { type_id: string; name: string }[] | undefined;
  /** What stands at the top of the page: whose picture, or the map with this seed. `beside`: see `place`; `stale`: it is still the last page's. */
  top?: { owner: string; seed: string; zoom: number; beside?: number; stale?: boolean };
  /** Gives the list of commands what can be adjusted here. */
  actions?: RefObject<(() => MenuItem[]) | null>;
  reload?: unknown;
  onError: (message: string | null) => void;
}) {
  const [menu, setMenu] = useState<(Target & { x: number; y: number; from: "card" | "page" | "button" }) | null>(null);
  const [busy, setBusy] = useState(false);
  // Read by the right-click handler, which is set up once.
  const pageRef = useRef(page);
  pageRef.current = page;
  /** Whose picture the file being picked becomes. */
  const target = useRef({ owner: "", name: "" });
  const file = useRef<HTMLInputElement>(null);
  const opener = useRef<HTMLElement | null>(null);
  const all = useSyncExternalStore(listen, () => chosen);

  /** What is being placed; `cards` holds a card's size, without it the top of the page. */
  const [adjusting, setAdjusting] = useState<{ owner: string; name: string; sha: string; cards?: [number, number] } | null>(null);
  // Placed was the picture it opened with: another one keeps its own place.
  const gone = !!adjusting && all[adjusting.owner] !== adjusting.sha;
  useEffect(() => {
    if (!gone) return;
    setAdjusting(null);
    onError(T.adjust.changed);
  }, [gone]);
  const [saving, setSaving] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  /** A picture just chosen, which may want adjusting. */
  const [fresh, setFresh] = useState<{ owner: string; name: string } | null>(null);
  const offer = useRef<HTMLParagraphElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!fresh) return;
    // Not while it is being used.
    const timer = setInterval(() => offer.current?.contains(document.activeElement) || offer.current?.matches(":hover") || setFresh(null), 10000);
    return () => clearInterval(timer);
  }, [fresh]);

  /** `offer`: whose picture this chooses, to be adjusted next. */
  const run = (action: () => Promise<unknown>, offer?: { owner: string; name: string }) => {
    onError(null);
    setFresh(null);
    setBusy(true);
    action()
      .then(loadPictures)
      .then(() => offer && setFresh(offer))
      .catch((err) => onError(errorMessage(err)))
      .finally(() => setBusy(false));
  };
  useEffect(() => {
    loadPictures().catch((err) => onError(errorMessage(err)));
  }, [reload]);
  useEffect(() => () => show({}, {}), []);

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
        const { picture, name, title, filed, kind, kindName, rel, phrase, from, to, tab } = card.dataset;
        const line = rel ? { id: rel, phrase: phrase!, from, to, own: "own" in card.dataset, fixed: "fixed" in card.dataset } : undefined;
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
  const choose = (owner: string, name: string) => () => {
    target.current = { owner, name };
    file.current!.click();
  };
  /** What can be done with the background of `page`. `covers`: whether something shows without one; `back`: the words for going back to it; `take`: the picture it can be. */
  const background = (page: string, whom: string, covers: boolean, back?: string, take?: string | null): MenuItem[] => {
    const owner = backgroundOf(page);
    const now = all[owner];
    return [
      { label: now ? T.pictures.changeBackground(whom) : T.pictures.chooseBackground(whom), icon: <Wallpaper {...icon} />, disabled: busy, run: choose(owner, whom) },
      ...(take && take !== now ? [{ label: T.pictures.asBackground(whom), icon: <ImageUp {...icon} />, disabled: busy, run: () => run(() => makePicture(owner, take), { owner, name: whom }) }] : []),
      ...(covers && now !== null ? [{ label: T.pictures.showMap(whom), icon: <MapIcon {...icon} />, disabled: busy, run: () => run(() => makePicture(owner, null)) }] : []),
      ...(now !== undefined
        ? [{ label: back ?? (now ? T.pictures.noBackground(whom) : T.pictures.noMap(whom)), icon: <Undo2 {...icon} />, disabled: busy, run: () => run(() => clearPicture(owner)) }]
        : []),
    ];
  };
  const adjustItem = (what: Omit<NonNullable<typeof adjusting>, "sha">, label: string): MenuItem => ({
    label,
    icon: <MoveIcon {...icon} />,
    disabled: busy,
    run: () => (setFresh(null), setProblem(null), setAdjusting({ ...what, sha: all[what.owner]! })),
  });
  /** Adjusting the picture at the top of the page that is open. */
  const adjustTop = (): MenuItem[] => {
    if (!shown || shown.stale || !all[shown.owner]) return [];
    const of = /^background:type:(.*)/.exec(shown.owner)?.[1];
    const type = of && typesOf?.(page)?.find((t) => t.type_id === of);
    // One set for a type moves on the pages of all its entries.
    return [adjustItem({ owner: shown.owner, name: type ? T.pictures.allOf(short(type.name)) : named(page.name) }, T.adjust.top)];
  };
  /** Adjusting a picture on cards and in rounds. */
  const adjustCards = (owner: string, name: string): MenuItem[] =>
    all[owner] && /^(entry|type|dir):/.test(owner) ? [adjustItem({ owner, name: named(name), cards: cardOf(owner) }, T.adjust.cards)] : [];
  if (actions) actions.current = () => (page.bare ? [] : [...adjustTop(), ...adjustCards(page.owner, page.name)]);
  /** What a click on the offer opens: the top of the page if the new picture stands there. */
  const offered = fresh && [...(fresh.owner === shown?.owner ? adjustTop() : []), ...adjustCards(fresh.owner, fresh.name)][0];
  /** What the top of a page shows, in words, and the lines that change it. */
  const backgrounds = (at: Target): { now?: string; items: MenuItem[][] } => {
    const picture = all[at.owner];
    const own = all[backgroundOf(at.owner)];
    const nowOwn = own ? T.pictures.nowOwn : own === null ? T.pictures.nowChosenMap : undefined;
    const without = picture ? T.pictures.nowPicture : T.pictures.nowMap;
    const back = picture ? T.pictures.backToPicture : undefined;
    if (at.owner === "universe") return { now: nowOwn ?? without, items: [background(at.owner, T.pictures.thisPage, !!picture, back)] };
    // Its entries may have pictures of their own, so a type can always choose the map.
    if (at.owner.startsWith("type:")) return { now: nowOwn ?? without, items: [background(at.owner, T.pictures.allOf(short(at.name)), true, undefined, picture)] };
    if (!at.owner.startsWith("entry:")) return { items: [] };
    const types = typesOf!(at);
    const from = types?.find((t) => all[backgroundOf(`type:${t.type_id}`)] !== undefined);
    const ofType = from && all[backgroundOf(`type:${from.type_id}`)];
    const nowType = from && (ofType ? T.pictures.nowOf(short(from.name)) : T.pictures.nowMapOf(short(from.name)));
    return {
      now: nowOwn ?? nowType ?? (types && without),
      items: [
        background(at.owner, T.pictures.thisEntry, from ? !!ofType : !!picture, from ? T.pictures.backTo(short(from.name)) : back, from && picture),
        ...(at.owner === page.owner ? (types ?? []) : []).slice(0, 1).map((t) => background(`type:${t.type_id}`, T.pictures.allOf(short(t.name)), true)),
      ],
    };
  };
  const top = menu && !menu.bare && typesOf ? backgrounds(menu) : { items: [] };
  const adjusted = ({ owner, name, sha }: NonNullable<typeof adjusting>) => ({
    owner,
    name,
    framing: framings[owner] ?? {},
    saving,
    problem,
    onCancel: () => saving || setAdjusting(null),
    onSave: (framing: Framing) => {
      setSaving(true);
      setProblem(null);
      setFraming(owner, sha, framing)
        .then(loadPictures)
        // shortcut: the page has this long to draw it finely before the quick drawing over it goes; let `fill` tell if a slow computer shows the old place in between.
        .then(() => new Promise((r) => setTimeout(r, 250)))
        .then(() => setAdjusting(null))
        .catch((err) => {
          setProblem(errorMessage(err));
          // It may be refused because of another picture, which only the store knows yet.
          return loadPictures().catch(() => {});
        })
        .finally(() => setSaving(false));
    },
  });
  const groups: MenuItem[][] = menu
    ? [
        ...(menu.from === "button" ? [] : items(menu, menu.from === "card")),
        menu.bare ? [] : [
          { label: all[menu.owner] ? T.pictures.change : T.pictures.choose, icon: <ImagePlus {...icon} />, disabled: busy, run: choose(menu.owner, menu.name) },
          ...adjustCards(menu.owner, menu.name),
          ...(menu.owner === page.owner ? adjustTop() : []),
          ...(all[menu.owner] ? [{ label: menu.ties ? T.ties.markAgain : typesOf ? T.pictures.remove : T.pictures.drawnMap, icon: typesOf ? <ImageOff {...icon} /> : <MapIcon {...icon} />, disabled: busy, run: () => run(() => clearPicture(menu.owner)) }] : []),
        ],
        ...top.items,
      ].filter((group) => group.length > 0)
    : [];
  // Over a picture shown large, the menu must be inside that dialog to lie on top of it.
  const over = menu && document.querySelector("[aria-modal][data-picture]");
  const within = (list: ReactNode) => (over ? createPortal(list, over) : list);
  return (
    <>
      {!page.bare && <button
        ref={button}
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
          if (picked) run(() => setPicture(target.current.owner, picked), target.current);
        }}
      />
      <p ref={offer} aria-live="polite" className={offered && !adjusting ? "toast" : "sr-only"}>
        {offered && !adjusting && (
          <>
            <span>{T.adjust.chosen}</span>
            <button type="button" className="ghost" onClick={() => {
              // This button goes; where the focus is now, the dialog gives it back.
              (button.current ?? opener.current)?.focus();
              offered.run();
            }}>
              <MoveIcon size={14} aria-hidden="true" /> {T.adjust.offer}
            </button>
          </>
        )}
      </p>
      {adjusting && !gone && (adjusting.cards
        ? <AdjustCards {...adjusted(adjusting)} map={{ seed: adjusting.owner.replace(/^\w+:/, ""), zoom: 85 }} shape={adjusting.cards} places={adjusting.owner.startsWith("entry:") ? ["card", "round", "box"] : ["card"]} />
        : <AdjustTop {...adjusted(adjusting)} map={shown!} />)}
      {busy && <span role="status" className="sr-only">{T.pictures.saving}</span>}
      {menu && within(
        <div
          key={`${menu.owner} ${menu.x} ${menu.y}`}
          ref={box}
          role="menu"
          aria-label={menu.title ?? named(menu.name)}
          aria-describedby={top.now && "menu-now"}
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
          {top.now && <small id="menu-now">{T.pictures.now(top.now)}</small>}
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
