import { Search as SearchIcon } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  type CanonStatus,
  type Category,
  type EntrySummary,
  errorMessage,
  type FieldDef,
  getType,
  listCanonStatuses,
  listLinkTargets,
  listTags,
  search,
  type SearchHit,
  type SearchResults,
} from "./api";

/** The core puts matched words between U+FDD0 and U+FDD1. */
const Marked = ({ text }: { text: string }) => text.split(/[\uFDD0\uFDD1]/).map((part, i) => (i % 2 ? <mark key={i}>{part}</mark> : part));
const plain = (text: string) => text.replace(/[\uFDD0\uFDD1]/g, "");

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
      .then((t) => live && setFields([...t.inherited.map((i) => i.field), ...t.fields].filter((f) => f.indexed)))
      .catch(fail);
    return () => {
      live = false;
    };
  }, [type]);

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

  const asked = !!(text.trim() || type || tag || status);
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
  }, [text, type, tag, status, field, value, timeline]);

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
        ? [["true", "Yes"], ["false", "No"]]
        : links
          ? targets.map((t) => [t.id, t.name])
          : null;

  return (
    <div
      className="dialog-backdrop search-backdrop"
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
      onKeyDown={(e) => {
        if (e.key === "Escape") onClose();
        if (e.key !== "Tab") return;
        // Focus stays in the dialog.
        const all = [...e.currentTarget.querySelectorAll<HTMLElement>("input, select")];
        const next = all.indexOf(document.activeElement as HTMLElement) + (e.shiftKey ? -1 : 1);
        e.preventDefault();
        all[(next + all.length) % all.length].focus();
      }}
    >
      <div className="search-dialog" tabIndex={-1} role="dialog" aria-modal="true" aria-label="Search">
        <label className="search-line">
          <SearchIcon size={20} aria-hidden="true" />
          <input
            ref={input}
            role="combobox"
            aria-label="Search everything"
            aria-expanded={hits.length > 0}
            aria-controls="search-hits"
            aria-activedescendant={hits.length ? `hit-${at}` : undefined}
            autoComplete="off"
            maxLength={300}
            placeholder="Search names, summaries and articles"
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
          <select aria-label="Type" className={type && "on"} value={type} onChange={(e) => setType(e.target.value)}>
            <option value="">Any type</option>
            {types.map((t) => (
              <option key={t.type_id} value={t.type_id}>{t.name}</option>
            ))}
          </select>
          {tags.length > 0 && (
            <select aria-label="Tag" className={tag && "on"} value={tag} onChange={(e) => setTag(e.target.value)}>
              <option value="">Any tag</option>
              {tags.map((t) => (
                <option key={t}>{t}</option>
              ))}
            </select>
          )}
          <select aria-label="Status" className={status && "on"} value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="">Any status</option>
            {statuses.map((s) => (
              <option key={s.key} value={s.key}>{s.label}</option>
            ))}
          </select>
          {fields.length > 0 && (
            <select aria-label="Field" className={fieldKey && "on"} value={fieldKey} onChange={(e) => setFieldKey(e.target.value)}>
              <option value="">Any field</option>
              {fields.map((f) => (
                <option key={f.key} value={f.key}>{f.label}</option>
              ))}
            </select>
          )}
          {field &&
            (choices ? (
              <select aria-label={field.label} className={value && "on"} value={value} onChange={(e) => setValue(e.target.value)}>
                <option value="">Any value</option>
                {choices.map(([key, label]) => (
                  <option key={key} value={key}>{label}</option>
                ))}
              </select>
            ) : (
              <input
                aria-label={field.label}
                placeholder={field.kind === "number" ? "is exactly…" : "contains…"}
                inputMode={field.kind === "number" ? "decimal" : undefined}
                value={value}
                onChange={(e) => setValue(e.target.value)}
              />
            ))}
        </div>
        {error && <p role="alert" className="field-problem">{error}</p>}
        <ul id="search-hits" role="listbox" aria-label="Results" className="search-hits">
          {hits.map((h, i) => (
            <li key={h.id} id={`hit-${i}`} role="option" aria-selected={i === at} onMouseMove={(e) => (e.movementX || e.movementY) && setAt(i)} onClick={() => pick(h)}>
              <div className="hit-top">
                <span className="entry-name"><Marked text={h.name} /></span>
                {h.alias && <small>also {h.alias}</small>}
                <small className="hit-type">{h.type_name} · {h.canon_label}</small>
              </div>
              {h.excerpt && <p><Marked text={h.excerpt} /></p>}
            </li>
          ))}
        </ul>
        <p className="search-foot" role="status">
          {!asked
            ? "Type a word, or pick a filter."
            : results && (hits.length === 0
              ? "Nothing found. Every word has to appear, so try fewer."
              : results.more
                ? `The first ${hits.length} results. Add a word or a filter to see fewer.`
                : `${hits.length} ${hits.length === 1 ? "result" : "results"}`)}
          <span aria-hidden="true"><kbd>↑</kbd><kbd>↓</kbd> choose <kbd>Enter</kbd> open <kbd>Esc</kbd> close</span>
        </p>
      </div>
    </div>
  );
}
