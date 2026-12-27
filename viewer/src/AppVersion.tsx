import { useEffect, useRef, useSyncExternalStore } from "react";
import { desktop, host, linux, message, type AppFound } from "./api";
import { updateAction } from "./platform";
import { say } from "./language/interface";
import { Button, Icon, Switch, useUI } from "./ui";

interface AppState {
  version?: string;
  installed?: boolean;
  manual?: boolean;
  step: "idle" | "looking" | "getting" | "here" | "opening";
  found?: AppFound;
  progress: number;
  error?: string;
}
let state: AppState = { step: "idle", progress: 0 };
const listeners = new Set<() => void>();
function set(changes: Partial<AppState>) {
  state = { ...state, ...changes };
  for (const tell of listeners) tell();
}
const subscribe = (tell: () => void) => (listeners.add(tell), () => void listeners.delete(tell));
export const useApp = () => useSyncExternalStore(subscribe, () => state);
export const useManualUpdates = () => useSyncExternalStore(subscribe, () => state.manual);

export async function lookForVersion(): Promise<AppFound | undefined> {
  if (!desktop || state.manual || state.step !== "idle") return undefined;
  set({ step: "looking", error: undefined });
  try {
    const found = await host.app.look();
    set({ found, step: "idle" });
    return found;
  } catch (e) {
    set({ step: "idle", error: message(e) });
  }
}
async function download() {
  set({ step: "getting", progress: 0, error: undefined });
  try {
    await host.app.download((p) => set({ progress: p.total ? p.done / p.total : 0 }));
    set({ step: "here" });
  } catch (e) {
    set({ step: "idle", error: message(e) });
  }
}
async function install() {
  set({ step: "opening", error: undefined });
  try {
    await host.app.install();
  } catch (e) {
    set({ step: "here", error: message(e) });
  }
}

/** Looks once after the start and says what it found. The reader decides about the rest in the settings. */
export function AppWatch() {
  const { settings, toast, go } = useUI();
  const wanted = useRef(true);
  wanted.current = settings.seen.appOnOpen !== false;
  useEffect(() => {
    if (!desktop) return;
    void host.app.version().then(set, () => undefined);
    const timer = setTimeout(async () => {
      if (!wanted.current) return;
      const found = await lookForVersion();
      if (found?.state !== "new") return set({ error: undefined });
      const text = `Version ${found.version} is here`;
      toast({ text, tone: "good", label: "See it", act: () => go({ page: "settings", open: ["app"] }) });
      void host.notify(say(text), "settings").catch(() => undefined);
    }, 4000);
    return () => clearTimeout(timer);
  }, []);
  return null;
}

export function AppVersion() {
  const { settings: { seen }, save, toast, route } = useUI();
  const { version, installed, manual, step, found, progress, error } = useApp();
  useEffect(() => {
    if (linux && version && route.open?.includes("app")) {
      document.querySelector('[data-ui="app-version"]')?.scrollIntoView({ block: "center" });
    }
  }, [route.open, version]);
  if (!desktop) return null;
  const fresh = found?.state === "new" ? found : undefined;
  const action = updateAction(linux, installed, manual || found?.state === "manual", !!fresh, step === "here" || step === "opening");
  const ready = linux ? "Downloaded and checked. The app will restart." : "Downloaded and checked. The installer opens and the app closes.";
  const line = error ?? (step === "looking" ? "Looking for a new version" : step === "getting" ? `Getting version ${fresh?.version}, ${Math.round(progress * 100)}%` : step === "here" || step === "opening" ? ready : fresh && !installed ? "This copy was not installed, so get the new one from the download page." : found?.state === "current" ? "This is the newest version." : "");
  const page = () => host.app.page().catch((e) => toast({ text: message(e), tone: "bad" }));
  if (action === "manual") {
    return (
      <section aria-label="App version" data-ui="app-version">
        <h2>App version</h2>
        <div className="setting">
          <span>{`Version ${version ?? ""}`}<small>Download the new .deb file and install it with your package manager.</small></span>
          <Button className="button" data-ui="app-page" onClick={() => void page()}>Open the download page</Button>
        </div>
      </section>
    );
  }
  if (action === "loading") return null;
  return (
    <section aria-label="App version" data-ui="app-version" data-state={step}>
      <h2>App version</h2>
      <div className="setting">
        <span>
          {fresh ? `Version ${fresh.version} is here. This is version ${version}.` : `Version ${version ?? ""}`}
          <small role="status">{line}</small>
          {step === "getting" && <progress aria-label={`Getting version ${fresh?.version}, ${Math.round(progress * 100)}%`} max={1} value={progress} />}
        </span>
        {action === "look" || !fresh ? (
          <Button className="button" data-ui="app-look" disabled={step === "looking"} onClick={() => void lookForVersion()}><Icon name="update" className={step === "looking" ? "spin" : undefined} />Check for updates</Button>
        ) : action === "page" ? (
          <Button className="button primary" data-ui="app-page" onClick={() => void page()}>Open the download page</Button>
        ) : action === "install" ? (
          <Button className="button primary" data-ui="app-install" disabled={step === "opening"} onClick={() => void install()}>{linux ? "Update and restart" : "Open the installer"}</Button>
        ) : (
          <Button className="button primary" data-ui="app-download" disabled={step === "getting"} onClick={() => void download()}>{fresh.bytes ? `Download, ${Math.max(1, Math.round(fresh.bytes / 1_048_576))} MB` : "Get it"}</Button>
        )}
      </div>
      {fresh?.notes && (
        <details className="app-notes" data-ui="app-notes">
          <summary>What is new in it</summary>
          <p translate="no">{fresh.notes}</p>
        </details>
      )}
      <Switch id="appOnOpen" label="Look for a new version when the app opens" on={seen.appOnOpen !== false} set={(appOnOpen) => save({ seen: { ...seen, appOnOpen } })} />
    </section>
  );
}
