import { Component, type ReactNode } from "react";
import { host, message } from "./api";
import { useUI } from "./ui";

/** Holds a page that fails to draw, so that the rest of the window stays usable. */
export class Guard extends Component<{ name: string; children: ReactNode }, { error?: unknown }> {
  state: { error?: unknown } = {};
  static getDerivedStateFromError(error: unknown) {
    return { error: error ?? "Unknown error" };
  }
  render() {
    return this.state.error === undefined ? this.props.children : <Broken name={this.props.name} error={this.state.error} />;
  }
}

function Broken({ name, error }: { name: string; error: unknown }) {
  const { route, copy, toast } = useUI();
  const ref = route.page === "entry" ? route.ref : undefined;
  const url = ref && ref.kind !== "guide" ? `https://create.roblox.com/docs/reference/engine/${ref.kind === "class" ? "classes" : ref.kind === "library" ? "libraries" : `${ref.kind}s`}/${ref.name}` : "https://create.roblox.com/docs";
  const details = [`Page: ${name}`, JSON.stringify(route), error instanceof Error ? (error.stack ?? error.message) : String(error)].join("\n");
  return (
    <div className="empty" role="alert" data-ui="page-error">
      <h1>{name}</h1>
      <p>This page could not be shown.</p>
      <div className="actions">
        <button type="button" className="button primary" data-ui="open-source" onClick={() => host.link(url).catch((e) => toast({ text: message(e), tone: "bad" }))}>Open on create.roblox.com</button>
        <button type="button" className="button" data-ui="copy-details" onClick={() => copy(details, "Details copied")}>Copy details</button>
      </div>
    </div>
  );
}
