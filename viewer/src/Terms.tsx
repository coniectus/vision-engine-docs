import { useEffect, useRef, useState } from "react";
import { desktop, host, linux, message, type Settings } from "./api";
import type { Toast } from "./store";
import { Icon } from "./ui";

/** Raise it when a line below changes its meaning. Everyone is asked again then. */
export const TERMS = 2;

const LOOKS = "It looks for a new version of itself on GitHub and installs one only when you say so.";
/** A .deb package never looks by itself. */
const MANUAL = "You can get app updates from GitHub.";
const lines = (manual: boolean) => [
  "Vision Engine Docs is free for noncommercial use. The license is PolyForm Noncommercial 1.0.0.",
  "Roblox did not make or approve this app. The documentation belongs to Roblox and its authors.",
  "It gets the documentation from Roblox and GitHub, and a language from Mozilla when you ask for one.",
  manual ? MANUAL : LOOKS,
  "Scripts and pictures that you give it are only read on this computer. They are never sent and never saved.",
  linux ? "It uses your system language. What you type and read stays on this computer." : "It reads the language of Windows to choose its own. What you type and read stays on this computer.",
];

/** Stands before everything else, once. Nothing connects before the answer. */
export function Terms({ settings, save, toast }: { settings: Settings; save: (changes: Partial<Settings>) => void; toast: (t: Toast) => void }) {
  const yes = useRef<HTMLButtonElement>(null);
  const [manual, setManual] = useState(false);
  useEffect(() => {
    yes.current?.focus({ preventScroll: true });
    if (linux) host.app.version().then((it) => setManual(it.manual), () => undefined);
  }, []);
  return (
    <main className="terms" data-ui="terms">
      <h1>Before you start</h1>
      <ul>{lines(manual).map((line) => <li key={line}><Icon name="check" /><span>{line}</span></li>)}</ul>
      <div className="actions">
        <button type="button" ref={yes} className="button primary" data-ui="terms-agree" onClick={() => save({ seen: { ...settings.seen, terms: TERMS } })}>Agree and start</button>
        <button type="button" className="button" data-ui="terms-license" onClick={() => void (desktop ? host.app.license() : Promise.resolve(void window.open("https://polyformproject.org/licenses/noncommercial/1.0.0", "_blank", "noopener,noreferrer"))).catch((e) => toast({ text: message(e), tone: "bad" }))}>Read the license</button>
        {desktop && <button type="button" className="button quiet" data-ui="terms-quit" onClick={() => void host.quit()}>Quit</button>}
      </div>
    </main>
  );
}
