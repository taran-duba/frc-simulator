import { Component, type ReactNode } from "react";

/** Without this, one error while drawing leaves an empty window until the app is restarted. */
export class Crash extends Component<{ children: ReactNode }, { error?: unknown }> {
  state: { error?: unknown } = {};
  static getDerivedStateFromError(error: unknown) {
    return { error: error ?? "Unknown error" };
  }
  render() {
    if (this.state.error === undefined) return this.props.children;
    return (
      <div className="alert" role="alert">
        <p>Something went wrong while drawing this page. Your saved projects are safe.</p>
        <p className="m">{String(this.state.error)}</p>
        <button className="primary" onClick={() => location.reload()}>
          Reload
        </button>
      </div>
    );
  }
}
