import { useEffect, useRef } from "react";
import { growing, SETTLED } from "./motion";

/** Things that touch their neighbors carry the ring on their inside. */
export const INSIDE = ".row, .place, .choice, .format, .node, .fold-button, .segments button, .menu button, .map-links button, .window-buttons button";
/** Text fields show the focus by their border. The page itself and a heading are no controls. */
export const NEVER = "main, h1, .layer, input:not([type='checkbox']), textarea, iframe";
const ROOM = 4;

/**
 * One ring for the whole window. It glides to what has the focus, takes its shape and is only there for the keyboard.
 * While it works the outlines of the style sheet rest. When it is gone they are back.
 */
export function Ring() {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const ring = box.current!;
    if (typeof ring.showPopover !== "function") return;
    const root = document.documentElement;
    let frame = 0;
    let target: Element | null = null;
    let drawn = "";
    const hide = () => ring.classList.remove("shown");
    const place = (glide: boolean) => {
      const el = document.activeElement;
      if (growing() || !el || el === document.body || el.matches(NEVER) || !el.matches(":focus-visible") || el.closest("[data-vw-inspect]")) return hide();
      const at = el.getBoundingClientRect();
      const room = el.closest("main")?.getBoundingClientRect();
      const outside = room && !el.closest(".player.mini, .player.full") && (at.bottom <= room.top || at.top >= room.bottom);
      if (!at.width || outside) return hide();
      if (el !== target) {
        if (target) watch.unobserve(target);
        watch.observe(el);
        target = el;
      }
      const gap = el.matches(INSIDE) ? 0 : ROOM;
      const round = parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0;
      // Beside the edge of the window the ring stays inside it.
      const left = Math.max(0, at.left - gap);
      const top = Math.max(0, at.top - gap);
      const bottom = Math.min(innerHeight, at.bottom + gap);
      const inside = room && !el.closest(".player.mini, .player.full");
      const shape = {
        left: `${left}px`,
        top: `${top}px`,
        width: `${Math.min(innerWidth, at.right + gap) - left}px`,
        height: `${bottom - top}px`,
        borderRadius: `${Math.max(2, round + gap)}px`,
        // What the page scrolled out of sight has no ring either.
        clipPath: inside ? `inset(${Math.max(0, room.top - top)}px 0 ${Math.max(0, bottom - room.bottom)}px 0)` : "",
      };
      const shown = ring.classList.contains("shown");
      const next = JSON.stringify(shape);
      if (shown && next === drawn) return;
      drawn = next;
      ring.classList.toggle("still", !glide || !shown);
      Object.assign(ring.style, shape);
      void ring.offsetWidth;
      ring.classList.add("shown");
    };
    const soon = (glide: boolean) => () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => place(glide));
    };
    const glide = soon(true);
    const follow = soon(false);
    const watch = new ResizeObserver(follow);
    const moved = new MutationObserver(follow);
    // The top layer keeps the ring above what fills the screen.
    const lift = () => {
      if (ring.matches(":popover-open")) ring.hidePopover();
      ring.showPopover();
      follow();
    };
    lift();
    root.dataset.ring = "";
    moved.observe(document.body, { childList: true, subtree: true });
    const calls: [string, () => void, boolean?][] = [["focusin", glide], ["focusout", glide], ["pointerdown", glide, true], ["keydown", glide, true], ["scroll", follow, true], ["resize", follow], ["transitionend", follow], ["animationend", follow], [SETTLED, glide], ["fullscreenchange", lift]];
    for (const [name, act, early] of calls) addEventListener(name, act, early);
    return () => {
      delete root.dataset.ring;
      cancelAnimationFrame(frame);
      watch.disconnect();
      moved.disconnect();
      for (const [name, act, early] of calls) removeEventListener(name, act, early);
    };
  }, []);
  return <div ref={box} className="glider" popover="manual" aria-hidden="true" data-gizmo="gzm-focus-ring" data-cmp="cmp-ring" />;
}
