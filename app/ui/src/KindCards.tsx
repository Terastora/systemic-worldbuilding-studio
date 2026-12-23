import { ArrowLeftRight, PenLine } from "lucide-react";
import type { RelationshipType } from "./api";
import { blankKind, readyFor } from "./readyKinds";
import { T } from "./texts";

/** Where a new kind begins: kinds that are ready, as sentences. `kinds`: what the universe has already. */
export default function KindCards({ kinds, onChoose }: { kinds: RelationshipType[]; onChoose: (kind: RelationshipType) => void }) {
  const [one, two] = T.kinds.exampleNames;
  return (
    <div className="ready">
      <h1>{T.kinds.newKind}</h1>
      <p>{T.kinds.startHow}</p>
      <button type="button" className="ready-card own" onClick={() => onChoose(blankKind)}>
        <PenLine size={18} aria-hidden="true" />
        <span>
          <b>{T.kinds.startNothing}</b> <small>{T.kinds.startNothingHow}</small>
        </span>
      </button>
      {readyFor(kinds).map((g) => (
        <section key={g.name} aria-label={g.name}>
          <h2>{g.name}</h2>
          <ul>
            {g.kinds.map((k) => (
              <li key={k.name}>
                <button type="button" className="ready-card" onClick={() => onChoose(k)}>
                  <span>
                    {one} <b>{k.forward_label}</b> {two}
                  </span>
                  {k.directed ? (
                    <small>
                      {two} {k.inverse_label} {one}
                    </small>
                  ) : (
                    <small>
                      <ArrowLeftRight size={12} aria-hidden="true" /> {T.relationships.sameBoth}
                    </small>
                  )}
                </button>
              </li>
            ))}
          </ul>
        </section>
      ))}
    </div>
  );
}
