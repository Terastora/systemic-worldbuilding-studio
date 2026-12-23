import { useRef, useState } from "react";
import { errorMessage, renameUniverse } from "./api";
import { T } from "./texts";

/** The universe's name, being written where it stands. `left`: the box lost the focus, which stays where it went. */
export default function UniverseName({ path, name, onDone }: { path: string; name: string; onDone: (left: boolean, box: HTMLElement) => void }) {
  const [text, setText] = useState(name);
  const [problem, setProblem] = useState("");
  const box = useRef<HTMLDivElement>(null);
  const state = useRef<"open" | "saving" | "done">("open");
  const done = (left: boolean) => {
    state.current = "done";
    onDone(left, box.current!);
  };
  const commit = (left: boolean) => {
    if (state.current !== "open") return;
    if (text.trim() === name) return done(left);
    state.current = "saving";
    renameUniverse(path, text).then(
      () => done(left),
      (err) => {
        state.current = "open";
        setProblem(errorMessage(err));
      },
    );
  };
  return (
    // A card opens its universe on a click and has its own right-click menu; the box wants neither.
    <div ref={box} className="rename" onClick={(e) => e.stopPropagation()} onContextMenu={(e) => e.stopPropagation()}>
      <input
        autoFocus
        aria-label={T.rename.name}
        aria-invalid={!!problem}
        value={text}
        onFocus={(e) => e.target.select()}
        onChange={(e) => {
          setText(e.target.value);
          setProblem("");
        }}
        onBlur={(e) => document.activeElement !== e.target && commit(true)}
        onKeyDown={(e) => {
          if (e.key !== "Enter" && e.key !== "Escape") return;
          e.preventDefault();
          e.stopPropagation();
          if (e.key === "Escape") done(false);
          else if (!e.nativeEvent.isComposing) commit(false);
        }}
      />
      {problem && <p role="alert" className="side-problem">{problem}</p>}
      <small>{T.rename.folderKept}</small>
    </div>
  );
}
