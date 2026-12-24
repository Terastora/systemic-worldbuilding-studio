import { Search as SearchIcon } from "lucide-react";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import {
  type CanonStatus,
  type Category,
  changes,
  type EntrySummary,
  errorMessage,
  type FieldDef,
  type Folder,
  getType,
  listCanonStatuses,
  listFolders,
  listLinkTargets,
  listTags,
  search,
  type SearchHit,
  type SearchResults,
} from "./api";
import { keepFocus } from "./dialog";
import { named } from "./shown";
import { AllOfTime } from "./AsOf";
import { T } from "./texts";

/** The core puts matched words between U+FDD0 and U+FDD1. */
const Marked = ({ text }: { text: string }) => text.split(/[\uFDD0\uFDD1]/).map((part, i) => (i % 2 ? <mark key={i}>{part}</mark> : part));
const plain = (text: string) => text.replace(/[\uFDD0\uFDD1]/g, "");

/** The select's value for the entries in no folder, which the core asks for as "". No folder's id. */
const NO_FOLDER = "none";

/** Every folder under its full path, in the tree's order. */
const paths = (folders: Folder[], parent: string | null = null, outer = ""): [string, string][] =>
  folders
    .filter((f) => f.parent_id === parent)
    .flatMap((f) => {
      const path = outer ? T.search.inside(outer, f.name) : f.name;
      return [[f.id, path], ...paths(folders, f.id, path)];
    });

/** Search over the whole universe (#11), as the timeline shows it. */
export default function Search({
  timeline,
  types,
  save,
  onOpen,
  onClose,
}: {
  timeline: string;
  types: Category[];
  /** Saves what is still waiting, so that it is found too. */
  save: () => Promise<void>;
  onOpen: (e: { id: string; name: string }) => void;
  onClose: () => void;
}) {
  const [text, setText] = useState("");
  const [type, setType] = useState("");
  const [tag, setTag] = useState("");
  const [status, setStatus] = useState("");
  const [fieldKey, setFieldKey] = useState("");
  const [value, setValue] = useState("");
  const [folder, setFolder] = useState("");
  const [folders, setFolders] = useState<Folder[]>([]);
  const [tags, setTags] = useState<string[]>([]);
  const [statuses, setStatuses] = useState<CanonStatus[]>([]);
  const [fields, setFields] = useState<FieldDef[]>([]);
  const [targets, setTargets] = useState<EntrySummary[]>([]);
  const [results, setResults] = useState<SearchResults | null>(null);
  const [at, setAt] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const fail = (err: unknown) => setError(errorMessage(err));
  /** Searches run one after another, the first one after the save; those typed over meanwhile are skipped. */
  const queue = useRef<Promise<unknown>>(undefined);
  /** Whether `results` answer what is asked now, and whether Enter was pressed before they did. */
  const current = useRef(false);
  const openFirst = useRef(false);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    input.current?.focus();
    listTags().then(setTags).catch(fail);
    listCanonStatuses().then(setStatuses).catch(fail);
    return () => before?.focus?.();
  }, []);

  useEffect(() => {
    setFields([]);
    setFieldKey("");
    if (!type) return;
    let live = true;
    getType(type)
      .then((t) => live && setFields([...t.inherited.map((i) => i.field), ...t.fields].filter((f) => f.indexed && !["calculated", "relationships", "sides"].includes(f.kind))))
      .catch(fail);
    return () => {
      live = false;
    };
  }, [type]);

  // Read again after every write, so that a folder renamed or deleted meanwhile doesn't stay.
  const written = useSyncExternalStore(changes.subscribe, changes.done);
  useEffect(() => {
    let live = true;
    listFolders(timeline)
      .then((f) => {
        if (!live) return;
        setFolders(f.folders);
        setFolder((now) => (f.folders.some((x) => x.id === now) || (now === NO_FOLDER && f.folders.length) ? now : ""));
      })
      .catch(fail);
    return () => {
      live = false;
    };
  }, [timeline, written]);

  const field = fields.find((f) => f.key === fieldKey);
  const links = field?.kind === "reference" || field?.kind === "reference_list";
  useEffect(() => {
    setValue("");
    setTargets([]);
    if (!field || !links) return;
    let live = true;
    listLinkTargets(timeline, field.target_type)
      .then((t) => live && setTargets(t))
      .catch(fail);
    return () => {
      live = false;
    };
  }, [fieldKey]);

  const asked = !!(text.trim() || type || tag || status || folder);
  useEffect(() => {
    setAt(0);
    current.current = openFirst.current = false;
    if (!asked) {
      setError(null);
      return setResults(null);
    }
    let live = true;
    const contains = field?.kind === "text" || field?.kind === "rich_text" || field?.kind === "date";
    const timer = setTimeout(() => {
      queue.current ??= save().catch(() => {});
      const answer = queue.current.then(
        async () =>
          live
            ? search(timeline, {
                text,
                type_id: type || null,
                tag: tag || null,
                canon_status: status || null,
                field: field && value.trim() ? { key: field.key, value, exact: !contains } : null,
                folder: folder === NO_FOLDER ? "" : folder || null,
              })
            : null,
      );
      queue.current = answer.catch(() => {});
      answer
        .then((r) => {
          if (!live || !r) return;
          current.current = true;
          setResults(r);
          setError(null);
          if (openFirst.current && r.hits.length) pick(r.hits[0]);
        })
        .catch((err) => {
          if (!live) return;
          setResults(null);
          fail(err);
        });
    }, 120);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [text, type, tag, status, field, value, folder, timeline]);

  const hits = results?.hits ?? [];
  useEffect(() => {
    document.getElementById(`hit-${at}`)?.scrollIntoView?.({ block: "nearest" });
  }, [at]);
  const pick = (hit: SearchHit) => {
    onClose();
    onOpen({ id: hit.id, name: plain(hit.name) });
  };
  const choices: [string, string][] | null = !field
    ? null
    : field.kind === "enum"
      ? field.options.map((o) => [o.key, o.label])
      : field.kind === "boolean"
        ? [["true", T.common.yes], ["false", T.common.no]]
        : links
          ? targets.map((t) => [t.id, named(t.name)])
          : null;

  return (
    <div
      className="dialog-backdrop search-backdrop"
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
      onKeyDown={(e) => {
        if (e.key === "Escape") onClose();
        keepFocus(e);
      }}
    >
      <div className="search-dialog" tabIndex={-1} role="dialog" aria-modal="true" aria-label={T.search.search}>
        <label className="search-line">
          <SearchIcon size={20} aria-hidden="true" />
          <input
            ref={input}
            role="combobox"
            aria-label={T.search.everything}
            aria-expanded={hits.length > 0}
            aria-controls="search-hits"
            aria-activedescendant={hits.length ? `hit-${at}` : undefined}
            autoComplete="off"
            maxLength={300}
            placeholder={T.search.ask}
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
              if (step && hits.length) {
                e.preventDefault();
                setAt((at + step + hits.length) % hits.length);
              }
              if (e.key === "Enter" && !e.nativeEvent.isComposing) {
                if (!current.current) openFirst.current = asked;
                else if (hits[at]) pick(hits[at]);
              }
            }}
          />
        </label>
        <div className="search-filters">
          <select aria-label={T.search.type} className={type && "on"} value={type} onChange={(e) => setType(e.target.value)}>
            <option value="">{T.search.anyType}</option>
            {types.map((t) => (
              <option key={t.type_id} value={t.type_id}>{t.name}</option>
            ))}
          </select>
          {tags.length > 0 && (
            <select aria-label={T.search.tag} className={tag && "on"} value={tag} onChange={(e) => setTag(e.target.value)}>
              <option value="">{T.search.anyTag}</option>
              {tags.map((t) => (
                <option key={t}>{t}</option>
              ))}
            </select>
          )}
          <select aria-label={T.search.status} className={status && "on"} value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="">{T.search.anyStatus}</option>
            {statuses.map((s) => (
              <option key={s.key} value={s.key}>{s.label}</option>
            ))}
          </select>
          {folders.length > 0 && (
            <select aria-label={T.search.folder} title={paths(folders).find(([id]) => id === folder)?.[1]} className={folder && "on"} value={folder} onChange={(e) => setFolder(e.target.value)}>
              <option value="">{T.search.anyFolder}</option>
              {paths(folders).map(([id, path]) => (
                <option key={id} value={id}>{path}</option>
              ))}
              <option value={NO_FOLDER}>{T.search.noFolder}</option>
            </select>
          )}
          {fields.length > 0 && (
            <select aria-label={T.search.field} className={fieldKey && "on"} value={fieldKey} onChange={(e) => setFieldKey(e.target.value)}>
              <option value="">{T.search.anyField}</option>
              {fields.map((f) => (
                <option key={f.key} value={f.key}>{f.label}</option>
              ))}
            </select>
          )}
          {field &&
            (choices ? (
              <select aria-label={field.label} className={value && "on"} value={value} onChange={(e) => setValue(e.target.value)}>
                <option value="">{T.search.anyValue}</option>
                {choices.map(([key, label]) => (
                  <option key={key} value={key}>{label}</option>
                ))}
              </select>
            ) : (
              <input
                aria-label={field.label}
                placeholder={field.kind === "number" ? T.search.exactly : T.search.contains}
                inputMode={field.kind === "number" ? "decimal" : undefined}
                value={value}
                onChange={(e) => setValue(e.target.value)}
              />
            ))}
        </div>
        {error && <p role="alert" className="field-problem">{error}</p>}
        <ul id="search-hits" role="listbox" aria-label={T.search.results} className="search-hits">
          {hits.map((h, i) => (
            <li key={h.id} id={`hit-${i}`} role="option" aria-selected={i === at} onMouseMove={(e) => (e.movementX || e.movementY) && setAt(i)} onClick={() => pick(h)}>
              <div className="hit-top">
                <span className="entry-name"><Marked text={named(h.name)} /></span>
                {h.alias && <small>{T.search.also(h.alias)}</small>}
                <small className="hit-type">{h.type_name} · {h.canon_label}</small>
              </div>
              {h.excerpt && <p><Marked text={h.excerpt} /></p>}
            </li>
          ))}
        </ul>
        <AllOfTime />
        <p className="search-foot" role="status">
          {!asked
            ? T.search.how
            : results && (hits.length === 0
              ? T.search.nothing
              : results.more
                ? T.search.first(hits.length)
                : T.search.count(hits.length))}
          <span aria-hidden="true"><kbd>↑</kbd><kbd>↓</kbd> {T.search.choose} <kbd>{T.common.enterKey}</kbd> {T.search.open} <kbd>{T.common.escKey}</kbd> {T.search.close}</span>
        </p>
      </div>
    </div>
  );
}
