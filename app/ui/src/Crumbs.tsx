import { ChevronRight } from "lucide-react";
import { useRef } from "react";
import type { Category, Entry } from "./api";
import { named } from "./shown";
import { T } from "./texts";

/** A type with those it is a kind of, the most general first. A circle (a damaged import) ends where it closes. */
export function categoryPath(types: Category[], id: string): Category[] {
  const path: Category[] = [];
  for (let next = types.find((t) => t.type_id === id); next && !path.includes(next); next = types.find((t) => t.type_id === path[0].parent_type_id)) path.unshift(next);
  return path;
}

/** The way up from an entry: its universe, and its type with the types above that. */
export default function Crumbs({ universe, types, entry, name, onUniverse, onType }: { universe: string; types: Category[] | null; entry: Entry; name: string; onUniverse: () => void; onType: (c: Category) => void }) {
  // While the types load again the last ones stay, so that nothing jumps.
  const last = useRef<Category[]>([]);
  if (types) last.current = types;
  const between = <ChevronRight size={12} aria-hidden="true" />;
  return (
    <nav className="crumbs" aria-label={T.views.where}>
      <ol>
        <li>
          <button type="button" data-picture="universe" data-name={universe} onClick={onUniverse}>{universe}</button>
        </li>
        {categoryPath(last.current, entry.type_id).map((t) => (
          <li key={t.type_id}>
            {between}
            <button type="button" data-picture={`type:${t.type_id}`} data-name={t.name} onClick={() => onType(t)}>{t.name}</button>
          </li>
        ))}
        <li>
          {between}
          <span aria-current="page">{named(name)}</span>
        </li>
      </ol>
    </nav>
  );
}
