/** How layers and the player move. A person who asked for less motion sees everything in its place at once. */
export const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const EASE = "cubic-bezier(0.2, 0, 0, 1)";
const MOVE = 260;
const FADE = 160;

let moving = 0;
/** True while something is still on its way, so that nothing is drawn around a place it only passes. */
export const growing = () => moving > 0;
export const SETTLED = "vw-settled";
/** Says that something has a new place, which no event of the browser tells. */
export const settled = () => dispatchEvent(new Event(SETTLED));

function run(el: HTMLElement, frames: Keyframe[]) {
  moving++;
  const motion = el.animate(frames, { duration: MOVE, easing: EASE });
  const done = () => {
    moving--;
    settled();
  };
  motion.onfinish = done;
  motion.oncancel = done;
}

/** Lets a layer grow out of what opened it. */
export function grow(el: HTMLElement, from?: Element | null) {
  if (calm() || !from) return;
  const a = from.getBoundingClientRect();
  const b = el.getBoundingClientRect();
  if (!a.width || !b.width) return;
  run(el, [
    { transform: `translate(${a.left + a.width / 2 - b.left - b.width / 2}px, ${a.top + a.height / 2 - b.top - b.height / 2}px) scale(${a.width / b.width})`, opacity: 0.3 },
    { transform: "none", opacity: 1 },
  ]);
}

/** Lets something that was at `from` glide to where it is now. */
export function fly(el: HTMLElement, from: DOMRect) {
  if (calm()) return;
  const to = el.getBoundingClientRect();
  if (!from.width || !to.width || (from.x === to.x && from.y === to.y && from.width === to.width)) return;
  run(el, [
    { translate: `${from.left - to.left}px ${from.top - to.top}px`, width: `${from.width}px`, height: `${from.height}px` },
    { translate: "0px 0px", width: `${to.width}px`, height: `${to.height}px` },
  ]);
}

/** A picture of a closed layer that fades away. It is no part of the page: nothing in it can be found or reached. */
export function fade(el: HTMLElement) {
  if (calm() || !el.parentElement) return;
  const ghost = el.cloneNode(true) as HTMLElement;
  for (const it of [ghost, ...ghost.querySelectorAll<HTMLElement>("*")]) for (const name of ["id", "role", "tabindex", "data-ui", "data-gizmo", "data-cmp", "data-layer", "data-cover"]) it.removeAttribute(name);
  ghost.inert = true;
  ghost.ariaHidden = "true";
  ghost.classList.add("ghost");
  el.parentElement.append(ghost);
  const motion = ghost.animate([{ opacity: 1 }, { opacity: 0 }], { duration: FADE });
  motion.onfinish = () => ghost.remove();
  motion.oncancel = () => ghost.remove();
}

/** Puts the focus somewhere and says whether it should be seen, which it is only when keys were used. */
export const focusOn = (el: HTMLElement | null | undefined, visible: boolean) => el?.focus({ preventScroll: true, focusVisible: visible } as FocusOptions);
/** Pressing something can take it away. The focus then goes to what stands in its place, or to the page. */
export function handOver(gone: Element) {
  const seen = byKeys();
  const { previousSibling: before, parentElement: room } = gone;
  requestAnimationFrame(() => {
    if (gone.isConnected || !room?.isConnected) return;
    let next: ChildNode | null = before ? before.nextSibling : room.firstChild;
    while (next && !(next instanceof HTMLElement)) next = next.nextSibling;
    focusOn(firstControl(next) ?? room.closest("main"), seen);
  });
}
const CONTROL = 'button:not(:disabled), input:not(:disabled), [tabindex="0"]';
export const firstControl = (el?: HTMLElement | null) => (el?.matches(CONTROL) ? el : el?.querySelector<HTMLElement>(CONTROL));
export const byKeys = () => !!document.activeElement?.matches(":focus-visible");
