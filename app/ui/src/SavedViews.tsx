import { Check, Pencil, Save, Trash2 } from "lucide-react";
import { type RefObject, useRef, useState } from "react";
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

  const follows = (p: GraphPreset, id: string) => p.kinds === null || p.kinds.includes(id);
  const off = view.off.filter((id) => kinds.some((k) => k.id === id));
  const now = { depth: view.steps, kinds: off.length ? kinds.map((k) => k.id).filter((id) => !off.includes(id)) : null, archived: view.archived, unsure: view.unsure };
  const isShown = (p: GraphPreset) => p.depth === now.depth && p.archived === now.archived && p.unsure === now.unsure && kinds.every((k) => follows(p, k.id) === !off.includes(k.id));
  const used = list.find((p) => p.id === using);

  const use = (p: GraphPreset) => {
    onView((v) => ({ ...v, steps: p.depth, off: kinds.map((k) => k.id).filter((id) => !follows(p, id)), archived: p.archived, unsure: p.unsure }));
    setUsing(p.id);
    onShow();
  };
  const putBack = (p: GraphPreset, text: string) => () => void saveGraphPreset(p).then(kept).then(() => onSay(T.folders.undone(text))).catch(onError);
  const offerUndo = (p: GraphPreset, text: string) => onSay(text, putBack(p, text));
  const replace: (p: GraphPreset) => MenuItem["run"] = (p) => () =>
    void saveGraphPreset({ ...p, ...now }).then(kept).then(() => (setUsing(p.id), offerUndo(p, T.savedViews.replaced(named(p.name))))).catch(onError);
  const rename = (p: GraphPreset): MenuItem => ({ label: T.savedViews.rename(named(p.name)), icon: <Pencil {...icon} />, run: () => setDialog(p) });
  const remove = (p: GraphPreset): MenuItem => ({
    label: T.savedViews.delete(named(p.name)),
    icon: <Trash2 {...icon} />,
    run: () => void deleteGraphPreset(p.id).then(load).then(() => offerUndo(p, T.savedViews.deleted(named(p.name)))).catch(onError),
  });
  const saveThis: MenuItem = { label: T.savedViews.saveThis, icon: <Save {...icon} />, run: () => setDialog({ id: "", name: "", ...now }) };

  /** What can be done with one view, or with the chart's button for all of them. */
  const menu = (id: string): MenuItem[][] => {
    const one = list.find((p) => p.id === id);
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
        keys: T.savedViews.about(p.depth, p.kinds?.filter((k) => !kinds.some((x) => x.id === k)).length ?? 0),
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
        onSave={(p) => saveGraphPreset(p).then(kept).then((saved) => (!p.id && setUsing(saved.id), setDialog(null)))}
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
