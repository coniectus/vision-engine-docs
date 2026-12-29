import { useEffect, useState } from "react";
import { host } from "./api";
import { keysFrom } from "./logic";
import { Button, Switch, useUI } from "./ui";

/** The keys of a helper that works in every program: which ones they are, and whether it has them. */
function KeySetting({ id, on, keys, other, ready: isReady, change, children }: { id: string; on: boolean; keys: string; other?: string; ready: () => Promise<boolean>; change: (keys: string) => void; children?: React.ReactNode }) {
  const [ready, setReady] = useState(true);
  const [asking, setAsking] = useState(false);
  const [wrong, setWrong] = useState<"common" | "taken">();
  useEffect(() => {
    if (!on) return setReady(true);
    let gone = false;
    // The change is saved first, and then the key is taken.
    const looks = [300, 1500].map((wait) => setTimeout(() => isReady().then((yes) => !gone && setReady(yes), () => undefined), wait));
    return () => {
      gone = true;
      looks.forEach(clearTimeout);
    };
  }, [on, keys]);
  const stop = () => {
    setAsking(false);
    setWrong(undefined);
  };
  return (
    <div className="setting">
      <span>
        Keys
        {asking && <small role="status">{wrong === "taken" ? "This app already uses those keys. Choose other ones." : wrong ? "Those keys would get in the way of other programs. Hold Ctrl and Shift with another key." : "Press the new keys now. Esc keeps the old ones."}</small>}
        {!asking && on && !ready && <small className="flagged" role="status">Another program already uses these keys. Choose other ones.</small>}
      </span>
      <div className="tools">
        {children}
        <button type="button" className="button" data-ui={`${id}-keys`} aria-pressed={asking} aria-label={`Change the keys, now ${keys}`} disabled={!on} onBlur={stop} onClick={() => setAsking(true)}
          onKeyDown={(e) => {
            if (!asking) return;
            e.preventDefault();
            e.stopPropagation();
            if (e.key === "Escape") return stop();
            const next = keysFrom(e.nativeEvent);
            if (next === null) return;
            if (!next) return setWrong("common");
            if (next === other) return setWrong("taken");
            change(next);
            stop();
          }}>
          <kbd translate="no">{asking ? "..." : keys}</kbd>
        </button>
      </div>
    </div>
  );
}

/** What works over other programs: the small search box, and reading a part of the screen. */
export function HudSettings() {
  const { settings: s, save } = useUI();
  return (
    <>
      <section aria-label="Small search box" data-ui="hud-settings">
        <h2>Small search box</h2>
        <Switch id="hud" label="Open a small search box with a key" note="Works in every program. Esc closes it." on={s.hud} set={(hud) => save({ hud })} />
        <KeySetting id="hud" on={s.hud} keys={s.hudKeys} other={s.screen ? s.screenKeys : undefined} ready={host.hud.ready} change={(hudKeys) => save({ hudKeys })}>
          <Button className="button quiet" data-ui="hud-try" onClick={() => void host.hud.show().catch(() => undefined)}>Try it</Button>
        </KeySetting>
      </section>
      <section aria-label="Read from screen" data-ui="screen-settings">
        <h2>Read from screen</h2>
        <Switch id="screen" label="Read text from a box that you draw" note="Only when you press the keys. The picture stays on this computer and is not saved." on={s.screen} set={(screen) => save({ screen })} />
        <KeySetting id="screen" on={s.screen} keys={s.screenKeys} other={s.hud ? s.hudKeys : undefined} ready={host.screen.ready} change={(screenKeys) => save({ screenKeys })} />
      </section>
    </>
  );
}
