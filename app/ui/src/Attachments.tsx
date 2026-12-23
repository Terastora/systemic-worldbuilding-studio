import { Captions, Download, Frame, FileText, ImagePlus, ImageUp, Move, MoveLeft, MoveRight, Plus, Trash2, Wallpaper, X, ZoomIn } from "lucide-react";
import { type CSSProperties, type KeyboardEvent, type RefObject, useEffect, useImperativeHandle, useRef, useState } from "react";
import { AdjustCards } from "./Adjust";
import { type Attachment, errorMessage, saveCopy, useAsPicture as makePicture } from "./api";
import { MOST } from "./FactBox";
import type { Files } from "./files";
import { picturesIn } from "./placed";
import { backgroundOf, loadPictures, type MenuItem } from "./pictures";
import { held, type Placing } from "./placing";
import Print from "./Print";
import Terrain from "./Terrain";
import { T } from "./texts";
import Viewer from "./Viewer";

/** The owner a picture or file has for the right-click menu (see `PageMenu`). */
export const FILE = "file:";
/** After it, for one in the fact box, which goes past its neighbours there. */
export const IN_BOX = "box:";
/** What the right-click menu and the command list ask of the pictures and files on the page. */
export type FileActions = {
  menu: (which: string) => MenuItem[][];
  choose?: () => void;
  /** Shows a picture large; `caption`: what the text calls it. */
  view?: (sha: string, caption: string) => void;
  /** What can be done with a picture wherever it is shown. */
  about?: (sha: string, caption: string) => MenuItem[];
  moveInBox?: (sha: string, by: 1 | -1) => void;
};
export const DRAWN = /^image\/(png|jpeg|webp|gif)$/;
const icon = { size: 15, "aria-hidden": true } as const;
/** The room a picture asks for: as wide as it is, within reason. */
const shape = (a: Attachment) => ({ "--r": Math.min(2.4, Math.max(0.6, a.width / a.height || 1)).toFixed(2) }) as CSSProperties;
const captionId = (sha: string) => `caption-${sha}`;
export const KEPT = { pictures: "kept-pictures", files: "kept-files" };

/**
 * While `add` is given, takes files dropped on `page`, or pasted with the focus anywhere but in a box. Listened for before
 * the text editors, which would put a file's contents or name into the text; App.tsx lets only this through.
 * Answers whether a file is being held over it, and tells `hold` where (null: nowhere).
 */
export function useTaking(page: RefObject<HTMLElement | null>, add: ((files: File[], e: DragEvent | ClipboardEvent) => void) | null, hold?: (e: DragEvent | null) => void): boolean {
  const [over, setOver] = useState(false);
  const now = useRef(add);
  now.current = add;
  const held = useRef(hold);
  held.current = hold;
  const taking = !!add;
  useEffect(() => {
    const el = page.current;
    if (!taking || !el) return;
    const hold = (e: DragEvent) => {
      if (!e.dataTransfer?.types.includes("Files")) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.type === "drop") {
        setOver(false);
        return now.current?.([...e.dataTransfer.files], e);
      }
      held.current?.(e);
      e.dataTransfer.dropEffect = "copy";
      setOver(true);
    };
    const leave = (e: DragEvent) => {
      if (el.contains(e.relatedTarget as Node | null)) return;
      setOver(false);
      held.current?.(null);
    };
    const paste = (e: ClipboardEvent) => {
      const on = e.target instanceof Element ? e.target : document.body;
      // Only the article takes pictures; a name or another box doesn't, nor does a dialog.
      if (document.querySelector("[aria-modal]") || on.closest("input, textarea") || (!el.contains(on) && on.closest("[contenteditable=true]"))) return;
      const files = [...(e.clipboardData?.files ?? [])];
      // Copied from a text, a picture is only its look: the text is what is wanted.
      if (!files.length || e.clipboardData!.getData("text/plain").trim()) return;
      e.preventDefault();
      e.stopPropagation();
      now.current?.(files, e);
    };
    const drags = ["dragenter", "dragover", "drop"] as const;
    el.dataset.takesFiles = "";
    drags.forEach((name) => el.addEventListener(name, hold, true));
    el.addEventListener("dragleave", leave);
    window.addEventListener("paste", paste, true);
    return () => {
      delete el.dataset.takesFiles;
      drags.forEach((name) => el.removeEventListener(name, hold, true));
      el.removeEventListener("dragleave", leave);
      window.removeEventListener("paste", paste, true);
      setOver(false);
    };
  }, [taking]);
  return over;
}

type Props = {
  files: Files;
  id: string;
  timeline: string;
  canon: boolean;
  editing: boolean;
  /** Whether the article is shown. The facts have only the pictures of the fact box, and what can be done with them. */
  shown: boolean;
  onShow: () => void;
  /** Not in the archive. */
  open: boolean;
  actions: RefObject<FileActions | null>;
  /** The article's text, which shows some of the pictures and takes more. */
  text: string;
  placing: RefObject<Placing | null>;
  onEdit: () => void;
  onSay: (text: string) => void;
  onRemoved: (text: string) => void;
  onError: (text: string) => void;
  /** Where the focus goes when the last one is gone. */
  onEmptied: () => void;
};

/** Under an entry's article: its pictures and files; while editing also their captions and the place to bring in more. */
export default function Attachments({ files, id, timeline, canon, editing, shown, onShow, open, actions, text, placing, onEdit, onSay, onRemoved, onError, onEmptied }: Props) {
  const list = files.list(id);
  const pictures = list.filter((a) => a.picture);
  const papers = list.filter((a) => !a.picture);
  const coming = files.coming(id);
  const { added, notes, problem } = files.of(id);
  const [viewing, setViewing] = useState<string | null>(null);
  const boxed = pictures.filter((a) => a.in_box);
  /** A picture of the fact box that is being placed in its frame there, and that frame's size. */
  const [adjusting, setAdjusting] = useState<{ sha: string; shape: [number, number] } | null>(null);
  const adjusted = boxed.find((a) => a.sha256 === adjusting?.sha);
  const inText = picturesIn(text);
  /** One that only the text still has, shown large. */
  const [loose, setLoose] = useState<{ sha256: string; name: string; caption: string } | null>(null);
  const large = loose && viewing === loose.sha256 && !pictures.some((p) => p.sha256 === viewing) ? [loose] : pictures;
  /** What goes into the text once that can be written. */
  const toPlace = useRef<string | null>(null);
  const place = () => {
    if (!toPlace.current || !editing || !placing.current) return;
    placing.current.put(toPlace.current);
    toPlace.current = null;
  };
  useEffect(place);
  const [told, setTold] = useState("");
  const input = useRef<HTMLInputElement>(null);
  /** What gets the focus once it is there: an element's id, or whose button. */
  const want = useRef<{ caption: string } | { owner: string } | null>(null);
  // After every drawing: moving a row in the page takes its focus, and so does closing the large view.
  const focusWanted = () => {
    if (!want.current) return;
    const el =
      "caption" in want.current
        ? document.getElementById(captionId(want.current.caption))
        : document.querySelector<HTMLElement>(`:is(.kept, .fact-box) [data-picture="${want.current.owner}"] button`);
    if (!el) return;
    want.current = null;
    el.focus();
  };
  useEffect(focusWanted);
  useEffect(() => {
    if (!viewing && document.activeElement === document.body) onEmptied();
  }, [viewing]);

  const nameOf = (a: Attachment) => a.caption || a.name;
  /** Said in the large view itself while it is open: nothing outside it is read out then. */
  const inView = useRef(false);
  inView.current = !!viewing;
  const say = (text: string) => {
    if (inView.current) setTold(text);
    onSay(text);
  };
  const fail = (err: unknown) => (inView.current ? say : onError)(errorMessage(err));
  const copy = (sha: string) => void saveCopy(id, sha).then((path) => say(T.files.copied(path))).catch(fail);
  const shut = () => {
    setViewing(null);
    setTold("");
  };
  // What is said of files that come in takes the place of an earlier word.
  useEffect(() => {
    if (coming.length) setTold("");
  }, [coming.length]);
  const move = (a: Attachment, by: 1 | -1, inBox = false) => {
    const kind = inBox ? boxed : a.picture ? pictures : papers;
    const to = kind.indexOf(a) + by;
    if (!open || !kind[to]) return;
    if (!viewing) want.current = { owner: FILE + (inBox ? IN_BOX : "") + a.sha256 };
    setTold(T.files.moved(nameOf(a), to + 1, kind.length));
    files.move(timeline, id, a.sha256, by, inBox);
  };
  /** Puts a picture into the fact box, or takes it out; `from`: the menu was opened there, where it is gone then. */
  const box = (a: Attachment, from = false) => {
    const at = boxed.indexOf(a);
    if (at < 0 && boxed.length >= MOST) return;
    if (from && !viewing) {
      const next = boxed[at + 1] ?? boxed[at - 1];
      if (next) want.current = { owner: FILE + IN_BOX + next.sha256 };
      else onEmptied();
    }
    files.show(timeline, id, a.sha256, { in_box: at < 0 });
    setTold((at < 0 ? T.files.nowInBox : T.files.nowOffBox)(nameOf(a)));
  };
  const remove = (a: Attachment) => {
    const kind = a.picture ? pictures : papers;
    const at = kind.indexOf(a);
    const next = kind[at + 1] ?? kind[at - 1] ?? list.find((x) => x !== a);
    if (!viewing) {
      if (next) want.current = { owner: FILE + next.sha256 };
      else onEmptied();
    }
    files.remove(timeline, id, a.sha256, () => {
      const words = (inText.has(a.sha256) ? T.placed.removedStill : T.files.removed)(nameOf(a));
      if (inView.current) setTold(words);
      onRemoved(words);
    });
  };
  /** Of a stored picture, whether the entry still has it or not. */
  const about = (sha: string, kept: Attachment | undefined, name: string, caption = ""): MenuItem[] => [
    ...(viewing
      ? []
      : [
          {
            label: T.files.view,
            icon: <ZoomIn {...icon} />,
            run: () => {
              if (!kept) setLoose({ sha256: sha, name, caption });
              setViewing(sha);
            },
          },
        ]),
    ...(kept ? [{ label: T.files.saveCopy, icon: <Download {...icon} />, run: () => copy(sha) }] : []),
  ];
  const uses = (sha: string, name: string): MenuItem[] => {
    const use = (owner: string, done: string) => () =>
      void makePicture(owner, sha)
        .then(loadPictures)
        .then(() => say(done))
        .catch(fail);
    return [
      { label: T.files.asPicture, icon: <ImageUp {...icon} />, run: use(`entry:${id}`, T.files.isPicture(name)) },
      { label: T.files.asBackground, icon: <Wallpaper {...icon} />, run: use(backgroundOf(`entry:${id}`), T.files.isBackground(name)) },
    ];
  };
  useImperativeHandle(actions, () => ({
    view: (sha, caption) => about(sha, pictures.find((p) => p.sha256 === sha), T.placed.picture, caption)[0]?.run(),
    about: (sha, caption) => {
      const kept = pictures.find((p) => p.sha256 === sha);
      return [...about(sha, kept, T.placed.picture, caption), ...(open ? uses(sha, caption || (kept ? nameOf(kept) : T.placed.picture)) : [])];
    },
    choose: open
      ? () => {
          onEdit();
          input.current?.click();
        }
      : undefined,
    moveInBox: (sha, by) => {
      const a = boxed.find((x) => x.sha256 === sha);
      if (a) move(a, by, true);
    },
    menu: (which): MenuItem[][] => {
      const inBox = which.startsWith(IN_BOX);
      const sha = inBox ? which.slice(IN_BOX.length) : which;
      const a = list.find((x) => x.sha256 === sha);
      if (!a) return [];
      const kind = inBox ? boxed : a.picture ? pictures : papers;
      const at = kind.indexOf(a);
      const full = !a.in_box && boxed.length >= MOST;
      return [
        about(sha, a, a.name).slice(a.picture ? 0 : -1),
        open
          ? [
              ...(a.picture ? [{ label: a.in_box ? T.files.offBox : full ? T.files.boxFull : T.files.toBox, icon: <Frame {...icon} />, disabled: full, run: () => box(a, inBox) }] : []),
              ...(a.in_box
                ? [
                    {
                      label: T.files.adjust,
                      icon: <Move {...icon} />,
                      run: () => {
                        // Its frame as it is on the screen, or about so while the box is hidden.
                        const frame = document.querySelector<HTMLElement>(`.fact-box [data-picture="${FILE}${IN_BOX}${sha}"]`);
                        shut();
                        setAdjusting({ sha, shape: [frame?.offsetWidth || 280, frame?.offsetHeight || 210] });
                      },
                    },
                  ]
                : []),
              {
                label: T.files.editCaption,
                icon: <Captions {...icon} />,
                run: () => {
                  want.current = { caption: sha };
                  shut();
                  onShow();
                  onEdit();
                  if (editing && !viewing) focusWanted();
                },
              },
              ...(a.picture
                ? [
                    {
                      label: T.placed.place,
                      icon: <ImagePlus {...icon} />,
                      run: () => {
                        toPlace.current = sha;
                        shut();
                        onShow();
                        onEdit();
                        if (!viewing) place();
                      },
                    },
                    ...uses(sha, nameOf(a)),
                  ]
                : []),
              { label: T.files.earlier, keys: "Ctrl+←", icon: <MoveLeft {...icon} />, disabled: at === 0, run: () => move(a, -1, inBox) },
              { label: T.files.later, keys: "Ctrl+→", icon: <MoveRight {...icon} />, disabled: at === kind.length - 1, run: () => move(a, 1, inBox) },
            ]
          : [],
        open ? [{ label: T.files.remove, icon: <Trash2 {...icon} />, run: () => remove(a) }] : [],
      ];
    },
  }));
  const keys = (a: Attachment) => (e: KeyboardEvent) => {
    const by = ({ ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 } as const)[e.key as "ArrowLeft"];
    // In a caption these keys go from word to word.
    if (!by || !e.ctrlKey || e.shiftKey || e.altKey || (e.target as Element).matches("input, textarea")) return;
    e.preventDefault();
    move(a, by);
  };
  const mark = (a: { sha256: string; name: string; caption: string }) => ({ "data-picture": FILE + a.sha256, "data-name": a.caption || a.name, "data-bare": true });
  const caption = (a: Attachment) => ({
    id: captionId(a.sha256),
    "aria-label": T.files.captionOf(a.name),
    placeholder: T.files.caption,
    value: a.caption,
    onChange: (e: { target: { value: string } }) => files.caption(timeline, id, a.sha256, e.target.value.replace(/[\r\n]+/g, " ")),
    onBlur: () => void files.save(id),
  });
  const [prints, sheets] = [true, false].map((drawn) => coming.filter((u) => DRAWN.test(u.file.type) === drawn));
  const waits = (key: number) => (key === coming[0].key ? T.files.storing : T.files.waiting);

  return (
    <>
      {shown && (pictures.length > 0 || prints.length > 0) && (
        <section className="kept" id={KEPT.pictures} tabIndex={-1} aria-label={T.files.pictures} data-part>
          <h2>{T.files.pictures}</h2>
          <ul className={`gallery${editing ? " editing" : ""}`}>
            {pictures.map((a) => (
              <li key={a.sha256} style={shape(a)} onKeyDown={keys(a)}>
                <span
                  className="plate"
                  {...mark(a)}
                  draggable={editing}
                  onDragStart={(e) => {
                    if (!editing) return;
                    e.dataTransfer.setData(FILE, a.sha256);
                    e.dataTransfer.effectAllowed = "move";
                    held.now = { sha: a.sha256, ratio: a.width / a.height || 1 };
                  }}
                  onDragEnd={() => (held.now = null)}
                >
                  <button type="button" className="look" aria-label={T.files.viewNamed(nameOf(a))} title={a.name} onClick={() => setViewing(a.sha256)}>
                    <Print sha={a.sha256} />
                  </button>
                  {editing && (
                    <span className="marks">
                      <button
                        type="button"
                        className="in-box"
                        aria-pressed={a.in_box}
                        aria-disabled={!a.in_box && boxed.length >= MOST}
                        aria-label={`${T.files.inBox}: ${nameOf(a)}`}
                        title={a.in_box ? T.files.offBox : boxed.length >= MOST ? T.files.boxFull : T.files.toBox}
                        onClick={() => box(a)}
                      >
                        {a.in_box ? <Frame size={13} aria-hidden="true" /> : <Plus size={13} aria-hidden="true" />} {a.in_box ? T.files.inBox : T.files.addToBox}
                      </button>
                      {inText.has(a.sha256) && <span className="in-text">{T.placed.inText}</span>}
                    </span>
                  )}
                  {editing && (
                    <button type="button" className="off" aria-label={T.files.removeNamed(a.name)} title={T.files.remove} onClick={() => remove(a)}>
                      <X size={14} aria-hidden="true" />
                    </button>
                  )}
                </span>
                {editing ? <textarea className="edit" rows={2} {...caption(a)} /> : a.caption && <p>{a.caption}</p>}
              </li>
            ))}
            {prints.map((u) => (
              <li key={u.key} style={{ "--r": 1.16 } as CSSProperties}>
                <span className="plate coming">
                  <span>
                    {u.file.name}
                    <small>{waits(u.key)}</small>
                  </span>
                </span>
              </li>
            ))}
          </ul>
        </section>
      )}
      {shown && (papers.length > 0 || sheets.length > 0) && (
        <section className="kept" id={KEPT.files} tabIndex={-1} aria-label={T.files.files} data-part>
          <h2>{T.files.files}</h2>
          <ul className="papers">
            {papers.map((a) => (
              <li key={a.sha256} {...mark(a)} onKeyDown={keys(a)}>
                <Paper kind={a.kind} />
                <span className="what">
                  <strong>{a.name}</strong>
                  {editing ? <input className="line" {...caption(a)} /> : a.caption && <em>{a.caption}</em>}
                </span>
                <small>{T.common.size(a.bytes)}</small>
                {editing ? (
                  <button type="button" className="ghost icon" aria-label={T.files.removeNamed(a.name)} title={T.files.remove} onClick={() => remove(a)}>
                    <X size={15} aria-hidden="true" />
                  </button>
                ) : (
                  <button type="button" className="ghost" aria-label={T.files.saveCopyNamed(a.name)} onClick={() => copy(a.sha256)}>
                    <Download size={14} aria-hidden="true" /> {T.files.saveCopy}
                  </button>
                )}
              </li>
            ))}
            {sheets.map((u) => (
              <li key={u.key}>
                <Paper kind="" />
                <span className="what">
                  <strong>{u.file.name}</strong>
                  <em>{waits(u.key)}</em>
                </span>
                <small>{T.common.size(u.file.size)}</small>
              </li>
            ))}
          </ul>
        </section>
      )}
      {shown && editing && (
        <div className="landing">
          <div className="chart">
            <Terrain owner="landing" seed={id} zoom={170} />
          </div>
          <strong>{T.files.bringIn}</strong>
          <span>
            {T.files.dropHow} <kbd>{T.files.pasteKeys}</kbd>
            {T.files.or}
          </span>
          <button type="button" className="primary" onClick={() => input.current!.click()}>
            <Plus size={14} aria-hidden="true" /> {T.files.choose}
          </button>
          {!canon && <small>{T.files.everywhere}</small>}
        </div>
      )}
      {open && (
        <input
          ref={input}
          type="file"
          multiple
          hidden
          aria-label={T.files.chosen}
          onChange={(e) => {
            files.add(id, [...(e.target.files ?? [])]);
            e.target.value = "";
          }}
        />
      )}
      {(problem || notes.length > 0) && (
        <div className="notes-stack">
          {problem && (
            <div role="alert" className="banner notes">
              <p>{T.files.notSaved(problem)}</p>
              <button type="button" className="ghost" onClick={() => void files.save(id)}>
                {T.files.tryAgain}
              </button>
            </div>
          )}
          {notes.length > 0 && (
            <div role="alert" className="banner notes">
              <div>
                {notes.map((n, i) => (
                  <p key={i}>
                    <b>{n.name}</b> {n.text}
                  </p>
                ))}
                {added > 0 && !coming.length && <p>{T.files.others(added)}</p>}
              </div>
              <button type="button" className="ghost icon" aria-label={T.common.close} onClick={() => files.dismiss(id)}>
                <X size={15} aria-hidden="true" />
              </button>
            </div>
          )}
        </div>
      )}
      <p aria-live="polite" className="sr-only">{coming.length ? T.files.storingNamed(coming[0].file.name, coming.length) : told || (added > 0 && T.files.stored(added))}</p>
      {viewing && <Viewer pictures={large} start={viewing} mark={(p) => FILE + p.sha256} onCopy={copy} said={told} onClose={shut} />}
      {adjusting && adjusted && (
        <AdjustCards
          sha={adjusting.sha}
          title={T.files.adjustOf(nameOf(adjusted))}
          name={nameOf(adjusted)}
          framing={{ box: adjusted.framing.all }}
          map={{ seed: boxed.length === 1 ? id : adjusting.sha, zoom: 110 }}
          shape={adjusting.shape}
          places={["box"]}
          saving={false}
          problem={null}
          onCancel={() => setAdjusting(null)}
          onSave={({ box }) => {
            // The numbers are the author's for this picture, whatever frame it stands in.
            files.show(timeline, id, adjusting.sha, { framing: box ? { all: box } : {} });
            setAdjusting(null);
          }}
        />
      )}
    </>
  );
}

/** A file that can't be drawn, as a sheet with its kind on it. */
export const Paper = ({ kind }: { kind: string }) => (
  <span className="paper">
    <FileText size={20} aria-hidden="true" />
    {kind && <b>{kind}</b>}
  </span>
);
