import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { MenuEntry } from "./BrowserGuards";
import { byKeys, fade, focusOn, grow } from "./motion";
import type { Toast } from "./store";
import { Icon, IconButton } from "./ui";

/* ---------- Panels and menus ---------- */

export interface Menu {
  items: MenuEntry[];
  x: number;
  y: number;
}

interface LayerProps {
  label: string;
  id: string;
  close: () => void;
  children?: ReactNode;
  menu?: Menu;
  /** The part this layer is an instance of. */
  gizmo?: string;
  className?: string;
  /** What it grows out of. */
  from?: Element | null;
  /** The control that gets the focus first: the one that changes nothing. */
  first?: string;
}

/** One layer above the page. It keeps the focus inside and gives it back to what opened it. */
export function Layer({ label, id, close, children, menu, gizmo, className = "dialog", from, first }: LayerProps) {
  const box = useRef<HTMLDivElement>(null);
  const behind = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = box.current!;
    const shade = behind.current!;
    const seen = byKeys();
    const opener = document.activeElement as HTMLElement | null;
    if (menu) {
      el.style.left = `${Math.max(8, Math.min(menu.x, innerWidth - el.offsetWidth - 8))}px`;
      el.style.top = `${Math.max(8, Math.min(menu.y, innerHeight - el.offsetHeight - 8))}px`;
    }
    else grow(el, from);
    focusOn(el.querySelector<HTMLElement>(menu ? "button:enabled" : `[data-ui="${first}"]`) ?? el, seen);
    return () => {
      if (!menu) fade(shade);
      if (el.contains(document.activeElement) || document.activeElement === document.body) focusOn(opener, byKeys());
    };
  }, []);
  function keys(e: React.KeyboardEvent) {
    const stops = Array.from(box.current!.querySelectorAll<HTMLElement>("button:enabled, input:enabled, [tabindex='0']")).filter((it) => it.checkVisibility());
    const at = stops.indexOf(document.activeElement as HTMLElement);
    const step = menu ? { ArrowDown: 1, ArrowUp: -1 }[e.key] : undefined;
    if (step) {
      e.preventDefault();
      focusOn(stops[(at + step + stops.length) % stops.length], true);
    } else if (e.key === "Tab") {
      e.preventDefault();
      focusOn(stops[(at + (e.shiftKey ? -1 : 1) + stops.length) % stops.length], true);
    }
  }
  return (
    <div ref={behind} className={menu ? "behind" : "shade"} data-layer="" data-cover="" onPointerDown={(e) => e.target === e.currentTarget && close()} onContextMenu={(e) => { if (e.target === e.currentTarget) { e.stopPropagation(); close(); } }}>
      <div ref={box} role={menu ? "menu" : "dialog"} aria-modal={menu ? undefined : true} tabIndex={-1} data-gizmo={gizmo} data-state={gizmo && "live"} data-vw-chrome="" data-ui={id} aria-label={label} className={`layer ${menu ? "menu" : className}`} onKeyDown={keys}>
        {menu
          ? menu.items.map((item, i) =>
              item === "separator" ? (
                <hr key={i} />
              ) : (
                <button type="button" role="menuitem" key={i} data-ui="menu-item" data-name={item.label} disabled={item.disabled} onClick={() => { close(); item.onSelect(); }}>
                  <span>{item.label}</span>
                  {item.shortcut && <kbd>{item.shortcut}</kbd>}
                </button>
              ),
            )
          : children}
      </div>
    </div>
  );
}

/* ---------- Toasts ---------- */

export type Shown = Toast & { id: number };

export function Toasts({ list, drop }: { list: Shown[]; drop: (id: number) => void }) {
  return (
    <div className="toasts" data-layer="" aria-live="polite" aria-relevant="additions">
      {list.map((t) => <Card key={t.id} item={t} drop={() => drop(t.id)} />)}
    </div>
  );
}

function Card({ item, drop }: { item: Shown; drop: () => void }) {
  const [held, setHeld] = useState({ pointer: false, focus: false });
  const latest = useRef(drop);
  latest.current = drop;
  const rest = held.pointer || held.focus;
  useEffect(() => {
    if (rest) return;
    const timer = setTimeout(() => latest.current(), 8000);
    return () => clearTimeout(timer);
  }, [rest]);
  return (
    <div className="toast" data-ui="toast" data-gizmo="gzm-toast" data-state="live" data-tone={item.tone} onPointerEnter={() => setHeld((h) => ({ ...h, pointer: true }))} onPointerLeave={() => setHeld((h) => ({ ...h, pointer: false }))} onFocus={() => setHeld((h) => ({ ...h, focus: true }))} onBlur={() => setHeld((h) => ({ ...h, focus: false }))}>
      <Icon name={({ bad: "alert", good: "check", wait: "update" } as const)[item.tone ?? "good"]} />
      <span data-cmp="cmp-message">{item.text}</span>
      {item.act && <button type="button" className="button" data-ui="toast-action" data-cmp="cmp-undo" onClick={() => { drop(); item.act!(); }}>{item.label}</button>}
      <IconButton id="toast-close" cmp="cmp-close" icon="close" label="Dismiss" act={drop} />
    </div>
  );
}

/* ---------- Find in page ---------- */

export function Find({ close }: { close: () => void }) {
  const [term, setTerm] = useState("");
  const [at, setAt] = useState(0);
  const [count, setCount] = useState(0);
  const moved = useRef(false);
  useEffect(() => {
    const main = document.querySelector("main")!;
    const mark = () => {
      const ranges: Range[] = [];
      const needle = term.toLowerCase();
      const words = needle ? document.createTreeWalker(main, NodeFilter.SHOW_TEXT) : null;
      for (let node = words?.nextNode(); node && ranges.length < 2000; node = words!.nextNode()) {
        const text = node.textContent!.toLowerCase();
        if (!text.includes(needle) || !node.parentElement?.checkVisibility() || node.parentElement.closest(".player")) continue;
        for (let i = text.indexOf(needle); i >= 0; i = text.indexOf(needle, i + needle.length)) {
          const range = new Range();
          range.setStart(node, i);
          range.setEnd(node, Math.min(i + needle.length, node.textContent!.length));
          ranges.push(range);
        }
      }
      setCount(ranges.length);
      CSS.highlights.set("found", new Highlight(...ranges));
      const current = ranges[at % ranges.length];
      if (!current) return void CSS.highlights.delete("found-current");
      CSS.highlights.set("found-current", new Highlight(current));
      if (!moved.current) return;
      moved.current = false;
      const box = main.getBoundingClientRect();
      const place = current.getBoundingClientRect();
      if (place.top < box.top + 8 || place.bottom > box.bottom - 8) main.scrollTop += place.top - box.top - box.height / 3;
    };
    moved.current = true;
    mark();
    const watch = new MutationObserver(mark);
    watch.observe(main, { subtree: true, childList: true, characterData: true });
    return () => {
      watch.disconnect();
      CSS.highlights.delete("found");
      CSS.highlights.delete("found-current");
    };
  }, [term, at]);
  const move = (n: number) => count && setAt((at + n + count) % count);
  return (
    <div className="find" role="search" aria-label="Find on this page">
      <div className="field">
        <Icon name="search" />
        <input autoFocus data-ui="find-input" aria-label="Find on this page" placeholder="Find on this page" spellCheck={false} value={term} onChange={(e) => { setTerm(e.target.value); setAt(0); }} onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); move(e.shiftKey ? -1 : 1); } }} />
      </div>
      <span className="muted" role="status" data-ui="find-count">{term && (count ? `${(at % count) + 1} of ${count}` : "Not on this page")}</span>
      <IconButton id="find-prev" icon="up" label="Previous" keys="Shift+Enter" disabled={!count} act={() => move(-1)} />
      <IconButton id="find-next" icon="down" label="Next" keys="Enter" disabled={!count} act={() => move(1)} />
      <IconButton id="find-close" icon="close" label="Close" keys="Esc" act={close} />
    </div>
  );
}
