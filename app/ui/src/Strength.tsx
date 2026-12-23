import { X } from "lucide-react";
import { T } from "./texts";

const words = T.relationships.strengths;
/** A strength kept as a word, from 1 to 5. Any other number stays the number it is. */
export const isStep = (n: number | null): n is number => n !== null && Number.isInteger(n) && n >= 1 && n <= words.length;

export function Marks({ n }: { n: number }) {
  return (
    <span className="strength-marks" aria-hidden="true">
      {words.map((w, i) => (
        <i key={w} className={i < n ? "on" : undefined} />
      ))}
    </span>
  );
}

/** How strong a relationship is, in five words to press; the chosen one pressed again clears it. */
export default function Strength({ value, onChange }: { value: number | null; onChange: (n: number | null) => void }) {
  return (
    <div className="strength wide" role="group" aria-label={T.relationships.strengthName} aria-describedby="rel-strength-how">
      <span className="ask">{T.relationships.strengthName}</span>
      <div className="steps">
        {words.map((word, i) => (
          <button key={word} type="button" aria-pressed={value === i + 1} onClick={() => onChange(value === i + 1 ? null : i + 1)}>
            <Marks n={i + 1} /> {word}
          </button>
        ))}
        {value !== null && !isStep(value) && (
          <span className="chip">
            {T.relationships.strength(value)}
            <button type="button" className="chip-remove" aria-label={T.relationships.strengthClear} title={T.relationships.strengthClear} onClick={() => onChange(null)}>
              <X size={12} aria-hidden="true" />
            </button>
          </span>
        )}
      </div>
      <small id="rel-strength-how">{T.relationships.strengthHow}</small>
    </div>
  );
}
