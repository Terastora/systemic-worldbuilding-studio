import { ChevronDown, ChevronRight } from "lucide-react";
import { type CSSProperties, type KeyboardEvent, type ReactNode, type RefObject, useState } from "react";
import type { Attachment } from "./api";
import { FILE, type FileActions, IN_BOX } from "./Attachments";
import { useRatio } from "./PlacedPicture";
import { useFramed, usePicture } from "./pictures";
import Print from "./Print";
import { named } from "./shown";
import { T } from "./texts";

/** The most pictures it takes; the core refuses more. */
export const MOST = 6;
/** More rows than this, and all but the first group are folded. */
const MANY = 16;
/** Narrower than this a picture is nowhere near filling the box: it gets a low frame rather than a large empty one. */
const TINY = 190;

/** Fields under their headings, those without one first. A heading of the same name goes on with its group. */
export function grouped<F extends { group?: string }>(fields: F[]): { name: string; fields: F[] }[] {
  const groups = new Map<string, F[]>([["", []]]);
  for (const f of fields) groups.set(f.group ?? "", [...(groups.get(f.group ?? "") ?? []), f]);
  return [...groups].map(([name, fields]) => ({ name, fields })).filter((g) => g.fields.length);
}

/** Width to height of a single picture's frame: its own, within reason. */
export const shapeOf = (ratio: number) => Math.min(16 / 9, Math.max(3 / 4, ratio || 1));
/** The same for picture `i` of `n`; the first of an odd number is wide. */
const shapeIn = (a: Attachment, i: number, n: number) =>
  n === 1 ? (a.width * 1.5 < TINY ? 16 / 9 : shapeOf(a.width / a.height)) : i === 0 && n % 2 ? 16 / 10 : n === 2 ? 4 / 5 : 4 / 3;

type Files = RefObject<FileActions | null>;
type Tile = { sha: string; name: string; caption: string; ratio: number; seed: string; set?: [number, number, number]; files?: Files; mark: object; onKeyDown?: (e: KeyboardEvent) => void };
/** A picture that opens large; without `files` only to look at. */
function Plate({ sha, name, caption, ratio, seed, set, files, mark, onKeyDown }: Tile) {
  const print = <Print sha={sha} how="box" set={set} seed={seed} />;
  return (
    <span className="plate" style={{ "--r": ratio } as CSSProperties} {...mark} onKeyDown={onKeyDown}>
      {files ? (
        <button type="button" className="look" aria-label={T.files.viewNamed(name)} onClick={() => files.current?.view?.(sha, caption)}>
          {print}
        </button>
      ) : (
        print
      )}
    </span>
  );
}
/** The entry's own picture, where none was chosen for the box. */
function OwnPicture({ id, name, sha, kept, files }: { id: string; name: string; sha: string; kept?: Attachment; files?: Files }) {
  const ratio = useRatio(sha, kept);
  const set = useFramed(`entry:${id}`, "box");
  // Its shape has to be known first, or the box would jump.
  if (ratio === undefined) return null;
  return <Plate sha={sha} name={name} caption="" ratio={shapeOf(ratio ?? 16 / 9)} seed={id} set={set} files={files} mark={files ? { "data-picture": `entry:${id}`, "data-name": name } : {}} />;
}

/** `problem`: one of its rows has something to put right; `block`: what stands there instead of rows, never folded. */
export type Group = { name: string; rows: ReactNode[]; problem?: boolean; block?: ReactNode };
type Props = {
  entry: { id: string; name: string; type_name: string };
  list: Attachment[];
  files?: Files;
  groups: Group[];
  /** The caption, given what stands in for it and whether there are pictures. */
  caption: (instead: string, pictures: boolean) => ReactNode;
  /** With the type and the name on top, where the page's title isn't just above. */
  head?: boolean;
  /** Never folds a group. */
  all?: boolean;
  editing?: boolean;
  /** Said when there is nothing in it. */
  none?: ReactNode;
};

/** An entry's facts at a glance, as the title block of a chart: pictures, their caption, and rows under headings. As wide as what it stands in. */
export default function FactBox({ entry, list, files, groups, caption, head, all, editing, none }: Props) {
  const own = usePicture(`entry:${entry.id}`);
  const shown = list.filter((a) => a.picture && a.in_box).slice(0, MOST);
  const name = named(entry.name);
  const words = caption(shown.map((a) => a.caption).filter(Boolean).join(" · "), shown.length > 0 || !!own);
  const keys = (a: Attachment) => (e: KeyboardEvent) => {
    const by = ({ ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 } as const)[e.key as "ArrowLeft"];
    if (!by || !e.ctrlKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    files?.current?.moveInBox?.(a.sha256, by);
  };
  const [open, setOpen] = useState<Record<string, boolean>>({});
  const many = !all && !editing && groups.reduce((n, g) => n + g.rows.length, 0) > MANY;
  const pictured = shown.length > 0 || !!own;
  if (none && !groups.length && !pictured && !words) return none;
  return (
    <div className="fact-box">
      <div className="fact-cols">
        {head && (
          <h2 className="fact-name">
            <small>{entry.type_name}</small> {name}
          </h2>
        )}
        {(pictured || words) && (
          <div className="fact-look">
            {shown.length > 0 ? (
              <div className={`fact-pictures${shown.length === 1 ? " one" : shown.length % 2 ? " odd" : ""}`}>
                {shown.map((a, i) => (
                  <Plate
                    key={a.sha256}
                    sha={a.sha256}
                    name={a.caption || a.name}
                    caption={a.caption}
                    ratio={shapeIn(a, i, shown.length)}
                    seed={shown.length === 1 ? entry.id : a.sha256}
                    set={a.framing.all}
                    files={files}
                    mark={files ? { "data-picture": FILE + IN_BOX + a.sha256, "data-name": a.caption || a.name, "data-bare": true } : {}}
                    onKeyDown={keys(a)}
                  />
                ))}
              </div>
            ) : (
              own && (
                <div className="fact-pictures one">
                  <OwnPicture key={own} id={entry.id} name={name} sha={own} kept={list.find((a) => a.sha256 === own)} files={files} />
                </div>
              )
            )}
            {words && <div className="fact-caption">{words}</div>}
          </div>
        )}
        {groups.length > 0 && (
          <div className="fact-groups">
            {groups.map((g, i) => {
              const folds = many && i > 0 && !g.block;
              const isOpen = !folds || (open[g.name] ?? !!g.problem);
              return (
                <div key={g.block ? " block" : g.name} className={`fact-group${g.block ? " whole" : ""}`} {...(g.name ? { role: "group", "aria-label": g.name, "data-part": "" } : {})}>
                  {g.name && (
                    <h3>
                      {folds ? (
                        <button type="button" className="ghost" aria-expanded={isOpen} onClick={() => setOpen({ ...open, [g.name]: !isOpen })}>
                          {isOpen ? <ChevronDown size={14} aria-hidden="true" /> : <ChevronRight size={14} aria-hidden="true" />} {g.name} <small>{T.views.rows(g.rows.length)}</small>
                        </button>
                      ) : (
                        <span>{g.name}</span>
                      )}
                    </h3>
                  )}
                  {g.block ?? (isOpen && <dl className={`infobox${editing ? " editing" : ""}`}>{g.rows}</dl>)}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
