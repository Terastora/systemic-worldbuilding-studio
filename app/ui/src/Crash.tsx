import { Component, type ReactNode } from "react";
import { T } from "./texts";

/** Round the whole app: a mistake in a screen says so instead of leaving an empty window. */
export default class Crash extends Component<{ children: ReactNode }, { crashed: boolean }> {
  state = { crashed: false };
  static getDerivedStateFromError = () => ({ crashed: true });
  render() {
    if (!this.state.crashed) return this.props.children;
    return (
      <main className="crash">
        <div className="dialog" role="alert">
          <h2>{T.crash.title}</h2>
          <p>{T.crash.text}</p>
          <button type="button" className="primary" autoFocus onClick={() => location.reload()}>
            {T.crash.reload}
          </button>
        </div>
      </main>
    );
  }
}
