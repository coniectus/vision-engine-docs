import { desktop, host, linux, message } from "./api";
import { libraryFolder } from "./platform";
import { bytes, stamp } from "./logic";
import { HudSettings } from "./HudSettings";
import { mediaSettings, type MediaSettings } from "./media";
import { useEffect, useRef, useState } from "react";
import { AppVersion } from "./AppVersion";
import { LanguageSettings } from "./language/LanguageSettings";
import { Button, Icon, IconButton, Segments, Switch, Waiting, useData, useUI } from "./ui";

export const SCALES = [1, 1.1, 1.25, 1.5, 1.75, 2];

/** What can be left out, with what loading it means where that is not said yet. */
const MEDIA: [keyof MediaSettings, string, string?][] = [
  ["pictures", "Pictures"],
  ["animations", "Animated pictures"],
  ["videos", "Videos"],
  ["sounds", "Sounds"],
  ["youtube", "YouTube videos", "Plays from YouTube, so Google can see your IP address."],
];

/** The parts of the page that a message can lead to, as `route.open` names them. */
const PARTS: Record<string, string> = { app: '[data-ui="app-version"]', tray: '[data-ui="tray-settings"]' };

/** Brings the named part into view and keeps it there while the parts above it still load, until the reader moves. */
function useLeadTo(open: string[] | undefined, done: () => void) {
  const page = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const part = open?.map((it) => PARTS[it]).find(Boolean);
    const box = page.current;
    if (!part || !box) return;
    const watch = new ResizeObserver(() => box.querySelector(part)?.scrollIntoView({ block: "center" }));
    const moves = ["wheel", "pointerdown", "keydown", "touchstart"];
    const leave = () => {
      stop();
      done();
    };
    const stop = () => {
      watch.disconnect();
      clearTimeout(timer);
      for (const move of moves) removeEventListener(move, leave, true);
    };
    const timer = setTimeout(leave, 5000);
    watch.observe(box);
    for (const move of moves) addEventListener(move, leave, { capture: true, passive: true });
    return stop;
  }, [open]);
  return page;
}

export function SettingsPage({ inspect, toggleInspect }: { inspect: boolean; toggleInspect: () => void }) {
  const { settings: s, save, status, store, copy, toast, route, patch } = useUI();
  const page = useLeadTo(route.open, () => patch({ open: undefined }));
  const history = useData("update.history", {});
  const media = mediaSettings(s.media);
  const [path, setPath] = useState("");
  const [tray, setTray] = useState(!linux);
  const updates = tray ? "Updates and tray" : "Updates";
  useEffect(() => {
    if (linux) host.trayAvailable().then(setTray, () => setTray(false));
    if (desktop) host.path().then(setPath, () => undefined);
  }, []);
  const at = SCALES.reduce((best, v, i) => (Math.abs(v - s.textScale) < Math.abs(SCALES[best] - s.textScale) ? i : best), 0);
  return (
    <div className="settings" ref={page}>
      <div className="page-head"><h1>Settings</h1></div>
      <section aria-label="Appearance">
        <h2>Appearance</h2>
        <div className="setting">
          <span>Theme</span>
          <Segments label="Theme" id="theme" value={s.theme === "light" ? "light" : "dark"} options={[["dark", "Dark"], ["light", "Light"]]} pick={(theme) => save({ theme })} />
        </div>
        <div className="setting">
          <span>Text size</span>
          <div className="stepper" role="group" aria-label="Text size">
            <IconButton id="text-smaller" icon="minus" label="Smaller text" disabled={at === 0} act={() => save({ textScale: SCALES[at - 1] })} />
            <output data-ui="text-scale" aria-live="polite">{Math.round(s.textScale * 100)}%</output>
            <IconButton id="text-larger" icon="plus" label="Larger text" disabled={at === SCALES.length - 1} act={() => save({ textScale: SCALES[at + 1] })} />
          </div>
        </div>
        <Switch id="showHidden" label="Show deprecated and internal" on={s.showHidden} set={(showHidden) => save({ showHidden })} />
      </section>
      <LanguageSettings />
      {desktop && !linux && <HudSettings />}
      <section aria-label="Media">
        <h2>Media</h2>
        <Switch id="media-show" label="Show media from Roblox" note="Loads from Roblox's servers while you read, so it needs internet and Roblox can see your IP address." on={media.show} set={(show) => save({ media: { ...media, show } })} />
        <div className="nested" role="group" aria-label="What to show">
          {MEDIA.map(([key, label, note]) => <Switch key={key} id={`media-${key}`} label={label} note={note} disabled={!media.show} on={media[key]} set={(on) => save({ media: { ...media, [key]: on } })} />)}
        </div>
        <Switch id="keepPlaying" label="Keep playing in a small window" note="When you go to another page. Otherwise it stops." on={s.seen.keepPlaying !== false} set={(keepPlaying) => save({ seen: { ...s.seen, keepPlaying } })} />
      </section>
      <section aria-label={updates} data-ui="tray-settings">
        <h2>{updates}</h2>
        <Switch id="updateOnOpen" label="Update when the app opens" on={s.updateOnOpen} set={(updateOnOpen) => save({ updateOnOpen })} />
        {tray && <Switch id="keepInTray" label="Stay in the tray when the window closes" on={s.keepInTray} set={(keepInTray) => save({ keepInTray })} />}
        {tray && <Switch id="dailyInTray" label="Update once a day while in the tray" on={s.dailyInTray} set={(dailyInTray) => save({ dailyInTray })} />}
        <Switch id="notifications" label={linux ? "Desktop notifications" : "Windows notifications"} note="Only when an update brought something new, or one you started failed" on={s.notifications} set={(notifications) => save({ notifications })} />
      </section>
      <section aria-label="Update history">
        <h2>Update history</h2>
        <Waiting of={history} rows={3} />
        {history.data && !history.data.items.length && <p className="muted">No updates yet.</p>}
        {history.data?.items.slice(0, 10).map((it) => (
          <div className="setting" key={it.id} data-ui="history" data-name={it.id}>
            <span>{it.summary}<small>{stamp(it.at)}</small></span>
            {it.canUndo && <Button className="button" data-ui="undo" data-name={it.id} disabled={store.job.busy} onClick={() => void store.undo(it.id)}><Icon name="undo" />Undo</Button>}
          </div>
        ))}
      </section>
      <AppVersion />
      <section aria-label="Data">
        <h2>Data</h2>
        <div className="setting">
          <span>Saved documentation<small>{path ? <code>{path}</code> : null}{path && ", "}{bytes(status.dbBytes)}</small></span>
          {path && (
            <div className="tools">
              <IconButton id="copy-path" icon="copy" label="Copy path" act={() => copy(path)} />
              <IconButton id="open-data" icon="folder" label="Open folder" act={() => host.reveal(libraryFolder(linux, path)).catch((e) => toast({ text: message(e), tone: "bad" }))} />
            </div>
          )}
        </div>
      </section>
      <section aria-label="For developers">
        <h2>For developers</h2>
        <Switch id="inspect" label="Developer inspect" note="Ctrl+Shift+X" on={inspect} set={toggleInspect} />
        <Switch id="freeze" label="Inspect a still picture of the window" on={!!s.seen.freeze} set={(freeze) => save({ seen: { ...s.seen, freeze } })} />
      </section>
    </div>
  );
}
