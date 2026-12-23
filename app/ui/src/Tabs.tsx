import { X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { named } from "./shown";
import { T } from "./texts";

type Box = { left: number; right: number };
/**
 * Tab `i` of a row is closed under the pointer: which tab takes its place, how wide it must be for its × to be
 * where the closed one was, and where the row then ends. Null when no tab is left to take it.
 */
export function fit(boxes: Box[], i: number) {
  const closed = boxes[i];
  const next = boxes[i + 1];
  const last = boxes[boxes.length - 1].right;
  if (next) return { at: i + 1, width: closed.right - closed.left, end: last - (next.right - closed.right) };
  if (i === 0) return null;
  return { at: i - 1, width: closed.right - boxes[i - 1].left, end: last };
}

/**
 * The strip of open pages; the first is the Overview, which stays. After a tab is closed with the mouse, the
 * widths are held until the pointer leaves, so that clicking the same spot again closes the next one.
 */
export default function Tabs({ tabs, active, archived, onOpen, onClose }: {
  tabs: { id: string; name: string }[];
  active: string;
  /** Whether the tab's entry was archived when last shown. */
  archived: (id: string) => boolean;
  onOpen: (tab: { id: string; name: string }) => void;
  onClose: (id: string) => void;
}) {
  const [held, setHeld] = useState<{ widths: Record<string, number>; room: number } | null>(null);
  const strip = useRef<HTMLUListElement>(null);
  const close = (id: string, byMouse: boolean) => {
    if (byMouse) {
      const list = strip.current!;
      const from = list.getBoundingClientRect().left - list.scrollLeft;
      const items = [...list.querySelectorAll<HTMLElement>("li[data-tab]")].slice(1);
      const boxes = items.map((li) => {
        const { left, right } = li.getBoundingClientRect();
        return { left: left - from, right: right - from };
      });
      const to = fit(boxes, items.findIndex((li) => li.dataset.tab === id));
      setHeld((h) => ({
        widths: to ? { ...h?.widths, [items[to.at].dataset.tab!]: to.width } : {},
        // A scrolled row must not get shorter than what is in sight, or it would slide. The window's width is
        // more than the strip's, which may itself grow when the details panel goes.
        room: to && list.scrollLeft > 0 ? Math.max(0, list.scrollLeft + window.innerWidth - to.end) : 0,
      }));
    }
    onClose(id);
  };
  // The open page's tab stays in sight, however many there are and however narrow the window gets.
  useEffect(() => {
    if (held) return;
    const show = () => strip.current?.querySelector(".tab.active")?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
    show();
    window.addEventListener("resize", show);
    return () => window.removeEventListener("resize", show);
  }, [active, tabs.length, !!held]);
  return (
    <nav aria-label={T.workspace.openPages}>
      <ul ref={strip} className={`tabs${held ? " held" : ""}`} onMouseLeave={() => setHeld(null)}>
        {tabs.map((t, i) => (
          <li
            key={t.id}
            data-tab={t.id}
            data-picture={i ? (t.id.includes(":") ? t.id.replace(/^edit:/, "type:") : `entry:${t.id}`) : "universe"}
            data-name={t.name}
            data-bare={!i || t.id.startsWith("kind:") ? "" : undefined}
            data-archived={archived(t.id) ? "" : undefined}
            className={`tab${active === t.id ? " active" : ""}`}
            style={held?.widths[t.id] ? { width: held.widths[t.id] } : undefined}
            // Without this the middle button starts scrolling with the pointer.
            onMouseDown={(e) => e.button === 1 && e.preventDefault()}
            onAuxClick={(e) => e.button === 1 && i > 0 && close(t.id, true)}
          >
            <button type="button" aria-current={active === t.id ? "page" : undefined} onClick={() => onOpen(t)}>
              {named(t.name)}
            </button>
            {i > 0 && (
              // `detail` is 0 when the button is pressed by keyboard.
              <button type="button" className="tab-close" aria-label={T.workspace.closeNamed(named(t.name))} onClick={(e) => close(t.id, e.detail > 0)}>
                <X size={13} aria-hidden="true" />
              </button>
            )}
          </li>
        ))}
        {!!held?.room && <li aria-hidden="true" className="tab-room" style={{ width: held.room }} />}
      </ul>
    </nav>
  );
}
