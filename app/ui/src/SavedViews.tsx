import { Check, Pencil, Save, Trash2 } from "lucide-react";
import { type RefObject, useEffect, useRef, useState } from "react";
import { deleteGraphPreset, errorMessage, type GraphPreset, graphPresets, type RelationshipType, saveGraphPreset } from "./api";
import { keepFocus, useDialogFocus } from "./dialog";
import type { MenuItem } from "./pictures";
import { named } from "./shown";
import { T } from "./texts";
import type { TiesView } from "./Ties";

/** Marks a saved view for the right-click menu; without an id, the chart's own button. */
export const SAVED_VIEW = "view:";
const icon = { size: 15, "aria-hidden": true } as const;

type Props = {
  kinds: RelationshipType[];
  view: TiesView;
  onView: (change: (v: TiesView) => TiesView) => void;
  /** A chart of ties is open. */
  shown: boolean;
  /** Opens the chart, or says why it can't. */
  onShow: () => void;
  onSay: (text: string, undo?: () => void) => void;
  onError: (err: unknown) => void;
};

/** Saved views of the chart of ties (#22): what to follow, not a place, so each can be used from any entry. */
export function useSavedViews({ kinds, view, onView, shown, onShow, onSay, onError }: Props) {
  const [list, setList] = useState<GraphPreset[]>([]);
  const [using, setUsing] = useState<string | null>(null);
  const [dialog, setDialog] = useState<GraphPreset | null>(null);
  const load = () => graphPresets().then((all) => setList(all ?? []));
  const kept = (saved: GraphPreset) => load().then(() => saved);
  /** What was refused may be because the list is old. */
  const failed = (err: unknown) => (onError(err), void load().catch(() => {}));
  /** Changes this much of a view as it is now, which another window may have changed; also says how it was. */
  const change = async (p: GraphPreset, part: Partial<GraphPreset>) => {
    const before = (await graphPresets()).find((v) => v.id === p.id) ?? p;
    return { before, saved: await kept(await saveGraphPreset({ ...before, ...part })) };
  };
  useEffect(() => {
    const onMenu = (e: MouseEvent) => void ((e.target as Element).closest?.(`[data-picture^="${SAVED_VIEW}"]`) && load().catch(() => {}));
    window.addEventListener("contextmenu", onMenu);
    return () => window.removeEventListener("contextmenu", onMenu);
  }, []);

  const follows = (p: GraphPreset, id: string) => p.kinds === null || p.kinds.includes(id);
  const off = view.off.filter((id) => kinds.some((k) => k.id === id));
  const now = { depth: view.steps, kinds: off.length ? kinds.map((k) => k.id).filter((id) => !off.includes(id)) : null, archived: view.archived, unsure: view.unsure, broken: false };
  const isShown = (p: GraphPreset) => p.depth === now.depth && p.archived === now.archived && p.unsure === now.unsure && kinds.every((k) => follows(p, k.id) === !off.includes(k.id));
  const used = list.find((p) => p.id === using);

  const use = (p: GraphPreset) => {
    if (p.broken) return onSay(T.savedViews.whyBroken(named(p.name)));
    onView((v) => ({ ...v, steps: p.depth, off: kinds.map((k) => k.id).filter((id) => !follows(p, id)), archived: p.archived, unsure: p.unsure }));
    setUsing(p.id);
    onShow();
  };
  const replace: (p: GraphPreset) => MenuItem["run"] = (p) => () =>
    void change(p, now)
      .then(({ before }) => {
        const text = T.savedViews.replaced(named(before.name));
        const { depth, kinds, archived, unsure } = before;
        setUsing(p.id);
        onSay(text, () => void change(p, { depth, kinds, archived, unsure }).then(() => onSay(T.folders.undone(text))).catch(failed));
      })
      .catch(failed);
  /** Made anew, under another name if its own was taken meanwhile. */
  const bringBack = async (p: GraphPreset) => {
    const taken = new Set((await graphPresets()).map((v) => v.name.toLowerCase()));
    let name = p.name;
    for (let n = 2; taken.has(name.toLowerCase()); n++) name = `${[...p.name].slice(0, 90).join("")} ${n}`;
    const saved = await kept(await saveGraphPreset({ ...p, id: "", name }));
    setUsing((id) => (id === p.id ? saved.id : id));
    return name;
  };
  const offerBack = (p: GraphPreset) => {
    const text = T.savedViews.deleted(named(p.name));
    const undo = () =>
      void bringBack(p)
        .then((name) => onSay(name === p.name ? T.folders.undone(text) : T.savedViews.broughtBack(named(name))))
        .catch((err) => (failed(err), offerBack(p)));
    onSay(text, p.broken ? undefined : undo);
  };
  const rename = (p: GraphPreset): MenuItem => ({ label: T.savedViews.rename(named(p.name)), icon: <Pencil {...icon} />, run: () => setDialog(p) });
  const remove = (p: GraphPreset): MenuItem => ({
    label: T.savedViews.delete(named(p.name)),
    icon: <Trash2 {...icon} />,
    run: () => void deleteGraphPreset(p.id).then(load).then(() => offerBack(p)).catch(failed),
  });
  const saveThis: MenuItem = { label: T.savedViews.saveThis, icon: <Save {...icon} />, run: () => setDialog({ id: "", name: "", ...now }) };

  /** What can be done with one view, or with the chart's button for all of them. */
  const menu = (id: string): MenuItem[][] => {
    const one = list.find((p) => p.id === id);
    if (one?.broken) return [[remove(one)]];
    if (one)
      return [
        [
          { label: T.savedViews.use(named(one.name)), icon: <Check {...icon} />, run: () => use(one) },
          rename(one),
          ...(shown && !isShown(one) ? [{ label: T.savedViews.replace, icon: <Save {...icon} />, run: replace(one) }] : []),
          remove(one),
        ],
        shown ? [saveThis] : [],
      ];
    if (id) return [];
    return [
      list.map((p) => ({
        label: named(p.name),
        keys: p.broken ? T.savedViews.broken : T.savedViews.about(p.depth, p.kinds?.filter((k) => !kinds.some((x) => x.id === k)).length ?? 0),
        icon: p === used ? <Check size={15} role="img" aria-label={T.savedViews.inUse} /> : <span className="no-icon" />,
        run: () => use(p),
      })),
      [
        saveThis,
        ...(used && !isShown(used) ? [{ label: T.savedViews.saveChanges(named(used.name)), icon: <Save {...icon} />, run: replace(used) }] : []),
        ...(used ? [rename(used), remove(used)] : []),
      ],
    ];
  };

  return {
    list,
    load,
    use,
    menu,
    saveThis,
    /** The view the chart was set to last. */
    using: used?.id,
    label: used ? T.savedViews.used(named(used.name), !isShown(used)) : "",
    dialog: dialog && (
      <ViewDialog
        view={dialog}
        keeps={dialog.id ? "" : T.savedViews.keeps(dialog.depth, dialog.kinds && kinds.filter((k) => follows(dialog, k.id)).map((k) => named(k.name)), dialog.unsure, dialog.archived)}
        onClose={() => setDialog(null)}
        onSave={async (p) => {
          try {
            if (p.id) await change(p, { name: p.name });
            else setUsing((await kept(await saveGraphPreset(p))).id);
            setDialog(null);
          } catch (err) {
            void load().catch(() => {});
            throw err;
          }
        }}
      />
    ),
  };
}

/** Asks for the name of a new view, or another one for a view that is there. */
function ViewDialog({ view, keeps, onSave, onClose }: { view: GraphPreset; keeps: string; onSave: (view: GraphPreset) => Promise<void>; onClose: () => void }) {
  const [name, setName] = useState(view.name);
  const [problem, setProblem] = useState("");
  const box = useRef<HTMLInputElement>(null);
  const saving = useRef(false);
  useDialogFocus(box as RefObject<HTMLElement | null>);
  const title = view.id ? T.savedViews.renameTitle(named(view.name)) : T.savedViews.saveTitle;
  return (
    <div
      className="dialog-backdrop"
      onKeyDown={(e) => {
        if (e.key === "Escape") onClose();
        keepFocus(e);
      }}
    >
      <div className="dialog" role="dialog" aria-modal="true" aria-label={title}>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (saving.current) return;
            saving.current = true;
            onSave({ ...view, name }).catch((err) => {
              saving.current = false;
              setProblem(errorMessage(err));
            });
          }}
        >
          <h2>{title}</h2>
          <label className="view-name">
            {T.savedViews.name}
            <input ref={box} value={name} aria-invalid={!!problem} onFocus={(e) => e.target.select()} onChange={(e) => (setName(e.target.value), setProblem(""))} />
          </label>
          {problem && <p role="alert" className="field-problem">{problem}</p>}
          {keeps && <p className="muted">{keeps}</p>}
          <div className="row">
            <button type="button" className="ghost" onClick={onClose}>{T.common.cancel}</button>
            <button type="submit" className="primary">{view.id ? T.savedViews.renameIt : T.savedViews.save}</button>
          </div>
        </form>
      </div>
    </div>
  );
}
