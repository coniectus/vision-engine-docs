import { Fragment, useEffect, useMemo, useReducer, useRef, useState, type ReactNode, type RefObject } from "react";

/**
 * Developer inspect, toggled by Ctrl+Shift+X or the context menu. Hover outlines the element under
 * the pointer. Click selects it and shows where it is: the page, the named regions around it, the
 * nearest heading, and a readable name such as `button "Copy"`. Below that are its layout, type, and
 * colors, plus the theme tokens whose values match those colors.
 *
 * Every copy starts with the page, so a pasted path says where it came from:
 *   short   Part.Anchored › Members › "Determines whether the part…"
 *   full    Roblox Docs Engine › Part.Anchored › Main › Members › Properties › button "Copy"
 *   report  Markdown with the page, viewport, theme, and each element's path, selector, and styles
 * With no element selected, the copies use the page text selection instead. Ctrl+C copies the short
 * path, and ArrowUp selects the parent.
 *
 * Freeze support:
 * When freeze is on, turning inspect on captures an inert snapshot of #root and all portals,
 * displays it at z-index 9990 over the live app, and routes picks to the copy. Live app listeners,
 * focus changes, and pointer events are blocked so fields do not lose focus and modals do not dismiss.
 * The snapshot wrapper is omitted from crumbs and selectors.
 *
 * Portable: an app passes `getPage` to name the current page. Regions are named from landmarks and
 * `aria-label`. `data-inspect-name` on any element overrides its name and makes it a crumb.
 * While inspect is on, clicks and mousedown events on the app are swallowed, so a pick never runs
 * the control it points at or closes underlying modals.
 * Read-only: no IPC, no network, and no file writes.
 */

/** The inspector's own elements (HUD card, outline badges). Inspect targets anything except this. */
const INSPECT_HUD = "[data-vw-inspect]";
const SNAPSHOT_CONTAINER = "[data-inspect-snapshot]";
const MAX_DATA_ATTRS = 24;

/** Theme color tokens. Computed colors are matched against these. */
const COLOR_TOKENS = [
  "--bg-canvas",
  "--bg-surface",
  "--bg-elevated",
  "--bg-input",
  "--bg-hover",
  "--bg-active",
  "--border-subtle",
  "--border-default",
  "--border-strong",
  "--text-primary",
  "--text-secondary",
  "--text-muted",
  "--accent",
  "--accent-muted",
  "--accent-border",
  "--accent-fill-hover",
  "--indicator",
  "--focus-ring",
  "--success",
  "--warning",
  "--danger",
  "--state-live",
  "--state-warming",
  "--state-unverifiable",
  "--state-blocked",
  "--state-idle",
  "--state-unattributed",
  "--syn-keyword",
  "--syn-type",
  "--syn-datatype",
  "--syn-func",
  "--syn-prop",
  "--syn-string",
  "--syn-number",
  "--syn-enum",
  "--syn-operator",
  "--syn-comment",
  "--syn-flag",
  "--kind-property",
  "--kind-function",
  "--kind-event",
  "--kind-callback",
  "--kind-enum",
  "--family-blue",
  "--family-cyan",
  "--family-green",
  "--family-grey",
  "--family-orange",
  "--family-pink",
  "--family-purple",
  "--family-red",
  "--family-yellow",
];

/** Computed color string (e.g. "rgb(13, 17, 23)") -> the token names that resolve to it. */
type TokenIndex = Map<string, string[]>;

interface Row {
  label: string;
  value: string;
  /** Present on color rows only. An empty list means no token matches. */
  tokens?: string[];
}

interface Inspection {
  tag: string;
  id: string;
  classes: string;
  sections: { title: string; rows: Row[] }[];
  data: { name: string; value: string }[];
}

interface Props {
  enabled: boolean;
  freeze?: boolean;
  onToggle: () => void;
  /** Names the page the person is on. Called at copy time. Defaults to the document title. */
  getPage?: () => InspectPage;
  /** A search field whose text Escape clears before it closes inspect. */
  searchInputRef?: RefObject<HTMLInputElement | null>;
}

export function isInspectChrome(node: EventTarget | null): boolean {
  return node instanceof Element && node.closest(INSPECT_HUD) !== null;
}

export function isSnapshotWrapper(node: EventTarget | null): boolean {
  return (
    node instanceof HTMLElement &&
    (node.hasAttribute("data-inspect-snapshot") || node.classList.contains("vw-inspect-freeze"))
  );
}

/** Captures an inert snapshot of the live page into a fixed container. */
function captureSnapshot(): HTMLElement {
  teardownSnapshot();

  const container = document.createElement("div");
  container.setAttribute("data-inspect-snapshot", "true");
  container.className = "vw-inspect-freeze";
  container.style.cssText =
    "position:fixed;inset:0;z-index:9990;pointer-events:auto;overflow:hidden;background:var(--bg-canvas);";

  const liveChildren = Array.from(document.body.children).filter((child) => {
    if (!(child instanceof HTMLElement)) return false;
    if (child === container) return false;
    if (child.hasAttribute("data-vw-inspect")) return false;
    const tag = child.tagName;
    if (tag === "SCRIPT" || tag === "STYLE" || tag === "LINK") return false;
    return true;
  }) as HTMLElement[];

  // Pair every live element with its clone before anything is removed or replaced. The state copy
  // below relies on this pairing, so it is built while both trees still have the same shape.
  const pairs: { src: HTMLElement; clone: HTMLElement }[] = [];
  for (const child of liveChildren) {
    const clone = child.cloneNode(true) as HTMLElement;
    if (child.id === "root") clone.setAttribute("data-inspect-live-id", "root");
    const liveNodes = [child, ...Array.from(child.querySelectorAll<HTMLElement>("*"))];
    const cloneNodes = [clone, ...Array.from(clone.querySelectorAll<HTMLElement>("*"))];
    const total = Math.min(liveNodes.length, cloneNodes.length);
    for (let i = 0; i < total; i++) pairs.push({ src: liveNodes[i], clone: cloneNodes[i] });
    container.appendChild(clone);
  }

  // The inspector renders inside the app tree, so its own HUD must be dropped from the copy.
  for (const hud of Array.from(container.querySelectorAll(INSPECT_HUD))) hud.remove();

  // Replace canvas and video elements with plain placeholder boxes of the same size.
  for (const { src, clone } of pairs) {
    if (!(src instanceof HTMLCanvasElement || src instanceof HTMLVideoElement)) continue;
    if (!container.contains(clone)) continue;
    const rect = src.getBoundingClientRect();
    const placeholder = document.createElement("div");
    placeholder.className = "vw-inspect-freeze-placeholder";
    placeholder.setAttribute("data-inspect-name", `${src.tagName.toLowerCase()} placeholder`);
    placeholder.style.width = `${Math.round(rect.width)}px`;
    placeholder.style.height = `${Math.round(rect.height)}px`;
    for (const attr of Array.from(clone.attributes)) {
      if (attr.name === "style") continue;
      if (attr.name === "class") placeholder.className += ` ${attr.value}`;
      else placeholder.setAttribute(attr.name, attr.value);
    }
    clone.replaceWith(placeholder);
  }

  // Attach before syncing scroll offsets so elements have layout.
  document.body.appendChild(container);
  document.body.setAttribute("data-vw-inspect-frozen", "true");

  for (const { src, clone } of pairs) {
    if (!container.contains(clone)) continue;

    if (src.scrollTop > 0) clone.scrollTop = src.scrollTop;
    if (src.scrollLeft > 0) clone.scrollLeft = src.scrollLeft;

    if (src instanceof HTMLInputElement && clone instanceof HTMLInputElement) {
      clone.value = src.value;
      clone.setAttribute("value", src.value);
      clone.checked = src.checked;
      if (src.checked) {
        clone.setAttribute("checked", "");
      } else {
        clone.removeAttribute("checked");
      }
    } else if (src instanceof HTMLTextAreaElement && clone instanceof HTMLTextAreaElement) {
      clone.value = src.value;
      clone.textContent = src.value;
    } else if (src instanceof HTMLSelectElement && clone instanceof HTMLSelectElement) {
      clone.value = src.value;
      for (let j = 0; j < src.options.length; j++) {
        if (clone.options[j]) clone.options[j].selected = src.options[j].selected;
      }
    }
  }

  return container;
}

/** Removes the frozen snapshot container and unhides live tooltips. */
function teardownSnapshot() {
  document.body.removeAttribute("data-vw-inspect-frozen");
  const existing = document.querySelector(SNAPSHOT_CONTAINER);
  if (existing) existing.remove();
}

export function DevInspect({ enabled, freeze = false, onToggle, getPage, searchInputRef }: Props) {
  const [hover, setHover] = useState<HTMLElement | null>(null);
  const [pinned, setPinned] = useState<HTMLElement | null>(null);
  const [selected, setSelected] = useState<HTMLElement[]>([]);
  const [multiSelect, setMultiSelect] = useState(true);
  const [confirmMessage, setConfirmMessage] = useState<string | null>(null);
  const [hoveredHud, setHoveredHud] = useState(false);
  const [hudButtonHovered, setHudButtonHovered] = useState(false);
  const [lockFullOpacity, setLockFullOpacity] = useState(false);
  const [altHeld, setAltHeld] = useState(false);
  const [snapshotRevision, setSnapshotRevision] = useState(0);

  const pinnedRef = useRef<HTMLElement | null>(null);
  const multiSelectRef = useRef(multiSelect);
  multiSelectRef.current = multiSelect;
  const confirmTimerRef = useRef<number | null>(null);
  // The latest copy and parent actions, for the window key listener.
  const copyRef = useRef<(format: CopyFormat) => boolean>(() => false);
  const parentRef = useRef<() => boolean>(() => false);

  const [, remeasure] = useReducer((n: number) => n + 1, 0);

  const pin = (el: HTMLElement | null) => {
    pinnedRef.current = el;
    setPinned(el);
  };

  const triggerConfirm = (msg: string) => {
    setConfirmMessage(msg);
    if (confirmTimerRef.current) clearTimeout(confirmTimerRef.current);
    confirmTimerRef.current = window.setTimeout(() => {
      setConfirmMessage(null);
      confirmTimerRef.current = null;
    }, 2500);
  };

  useEffect(() => {
    return () => {
      if (confirmTimerRef.current) clearTimeout(confirmTimerRef.current);
    };
  }, []);

  // Manage frozen snapshot lifecycle and capture-phase live event blocking.
  useEffect(() => {
    if (!enabled || !freeze) {
      teardownSnapshot();
      return;
    }

    captureSnapshot();

    // Prevent live controls from losing focus or receiving pointer events while frozen.
    const blockLiveFocus = (e: FocusEvent) => {
      const target = e.target as Node | null;
      if (
        target &&
        !isInspectChrome(target) &&
        !(target instanceof Element && target.closest(SNAPSHOT_CONTAINER))
      ) {
        e.preventDefault();
        e.stopImmediatePropagation();
      }
    };

    const blockLivePointer = (e: Event) => {
      const target = e.target as Node | null;
      if (
        target &&
        !isInspectChrome(target) &&
        !(target instanceof Element && target.closest(SNAPSHOT_CONTAINER))
      ) {
        e.preventDefault();
        e.stopImmediatePropagation();
      }
    };

    window.addEventListener("blur", blockLiveFocus, true);
    window.addEventListener("focusout", blockLiveFocus, true);
    window.addEventListener("pointerdown", blockLivePointer, true);
    window.addEventListener("pointerup", blockLivePointer, true);

    return () => {
      window.removeEventListener("blur", blockLiveFocus, true);
      window.removeEventListener("focusout", blockLiveFocus, true);
      window.removeEventListener("pointerdown", blockLivePointer, true);
      window.removeEventListener("pointerup", blockLivePointer, true);
      teardownSnapshot();
    };
  }, [enabled, freeze, snapshotRevision]);

  // Track Alt key hold to force 100% opacity when clicking controls inside HUD.
  useEffect(() => {
    const onKeyChange = (e: KeyboardEvent) => {
      if (e.key === "Alt") {
        setAltHeld(e.type === "keydown");
      }
    };
    const onWindowBlur = () => {
      setAltHeld(false);
    };
    window.addEventListener("keydown", onKeyChange, true);
    window.addEventListener("keyup", onKeyChange, true);
    window.addEventListener("blur", onWindowBlur);
    return () => {
      window.removeEventListener("keydown", onKeyChange, true);
      window.removeEventListener("keyup", onKeyChange, true);
      window.removeEventListener("blur", onWindowBlur);
    };
  }, []);

  // Captured on window so no page handler sees the chord first.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.isComposing) return;
      if (e.ctrlKey && e.shiftKey && !e.altKey && e.key.toLowerCase() === "x") {
        e.preventDefault();
        e.stopPropagation();
        onToggle();
        return;
      }
      if (!enabled) return;

      // Ctrl+C copies the short path, unless a text field or the panel holds a text selection.
      if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "c") {
        const sel = window.getSelection();
        const panelSelection = sel && !sel.isCollapsed && isInspectChrome(sel.anchorNode?.parentElement ?? null);
        if (fieldHasSelection(document.activeElement) || panelSelection) return;
        if (copyRef.current("short")) {
          e.preventDefault();
          e.stopPropagation();
        }
        return;
      }

      if (
        e.key === "ArrowUp" &&
        !e.ctrlKey &&
        !e.altKey &&
        !e.shiftKey &&
        !isTextEntry(document.activeElement) &&
        parentRef.current()
      ) {
        e.preventDefault();
        e.stopPropagation();
        return;
      }

      if (e.key === "Escape" && pinnedRef.current) {
        const active = document.activeElement;
        const searchInput = searchInputRef?.current;
        const anotherOverlayIsOpen = document.querySelector(
          "dialog[open], [role='menu'][aria-label='Context menu'], [role='dialog'][data-vw-chrome]",
        );
        if (
          (active === searchInput && Boolean(searchInput?.value.length)) ||
          anotherOverlayIsOpen
        ) {
          return;
        }
        e.preventDefault();
        e.stopPropagation();
        onToggle();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [enabled, onToggle, searchInputRef]);

  // Temporarily disable data-tauri-drag-region across the entire document while inspect is enabled.
  useEffect(() => {
    if (!enabled) return;

    const disableDrag = () => {
      const dragEls = document.querySelectorAll<HTMLElement>("[data-tauri-drag-region]");
      dragEls.forEach((el) => {
        const val = el.getAttribute("data-tauri-drag-region") || "";
        el.setAttribute("data-vw-saved-drag-region", val);
        el.removeAttribute("data-tauri-drag-region");
      });
    };

    disableDrag();

    const observer = new MutationObserver(() => {
      disableDrag();
    });

    observer.observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["data-tauri-drag-region"],
    });

    return () => {
      observer.disconnect();
      const savedEls = document.querySelectorAll<HTMLElement>("[data-vw-saved-drag-region]");
      savedEls.forEach((el) => {
        const val = el.getAttribute("data-vw-saved-drag-region") || "";
        el.setAttribute("data-tauri-drag-region", val);
        el.removeAttribute("data-vw-saved-drag-region");
      });
    };
  }, [enabled]);

  // Capture phase listeners to pick elements, outline hover, and swallow native clicks/pointer events.
  useEffect(() => {
    if (!enabled) {
      setHover(null);
      pin(null);
      setSelected([]);
      return;
    }

    const onMove = (e: MouseEvent) => setHover(pick(e.clientX, e.clientY));

    const onPointerDown = (e: PointerEvent) => {
      if (isInspectChrome(e.target)) return;
      e.preventDefault();
      e.stopPropagation();
    };

    const onMouseDown = (e: MouseEvent) => {
      if (isInspectChrome(e.target)) return;
      e.preventDefault();
      e.stopPropagation();
    };

    const onClick = (e: MouseEvent) => {
      if (isInspectChrome(e.target)) return; // The Inspect HUD controls keep working.
      e.preventDefault();
      e.stopPropagation();

      const el = pick(e.clientX, e.clientY);
      if (!el) return;

      const isMulti = multiSelectRef.current || e.shiftKey || e.ctrlKey || e.metaKey;
      if (isMulti) {
        setSelected((prev) => {
          const exists = prev.includes(el);
          if (exists) {
            const next = prev.filter((item) => item !== el);
            if (pinnedRef.current === el) {
              pin(next.length > 0 ? next[next.length - 1] : null);
            }
            return next;
          } else {
            pin(el);
            return [...prev, el];
          }
        });
      } else {
        setSelected([el]);
        pin(el);
      }
    };

    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("mousedown", onMouseDown, true);
    window.addEventListener("click", onClick, true);
    window.addEventListener("mousemove", onMove, true);
    window.addEventListener("scroll", remeasure, true);
    window.addEventListener("resize", remeasure);

    return () => {
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("mousedown", onMouseDown, true);
      window.removeEventListener("click", onClick, true);
      window.removeEventListener("mousemove", onMove, true);
      window.removeEventListener("scroll", remeasure, true);
      window.removeEventListener("resize", remeasure);
    };
  }, [enabled]);

  const liveSelected = useMemo(() => selected.filter((el) => el.isConnected), [selected]);
  const pinnedLive = pinned?.isConnected ? pinned : null;
  const hoverLive = hover?.isConnected ? hover : null;
  const tokens = useMemo(() => (pinnedLive ? tokenIndex() : null), [pinnedLive]);

  if (!enabled) return null;

  const info = pinnedLive && tokens ? describeElement(pinnedLive, tokens) : null;
  const page = getPage?.() ?? fallbackPage();
  const pinnedLoc = pinnedLive ? locate(pinnedLive) : null;
  const textTarget = liveSelected.length === 0 ? textSelectionTarget() : null;
  const targets: Target[] = textTarget ? [textTarget] : liveSelected.map(elementTarget);

  const canSelect = (el: HTMLElement | null): el is HTMLElement =>
    Boolean(
      el &&
        el !== document.body &&
        el !== document.documentElement &&
        !isInspectChrome(el) &&
        !isSnapshotWrapper(el),
    );

  /** Pins an element. Multi-select adds it; otherwise it replaces the selection. */
  const select = (el: HTMLElement) => {
    pin(el);
    setSelected((prev) => (multiSelect ? (prev.includes(el) ? prev : [...prev, el]) : [el]));
  };

  const canStepParent = Boolean(pinnedLive && canSelect(pinnedLive.parentElement));

  const handleSelectParent = (): boolean => {
    const parent = pinnedLive?.parentElement ?? null;
    if (!canSelect(parent)) return false;
    select(parent);
    return true;
  };

  const handleClear = () => {
    setSelected([]);
    pin(null);
  };

  const handleRefreshSnapshot = () => {
    setSnapshotRevision((r) => r + 1);
    setSelected((prev) => prev.filter((el) => el.isConnected));
    triggerConfirm("Snapshot refreshed");
  };

  /** Copies the selection, or the page text selection, in one format. False when there is nothing to copy. */
  const copyAs = (format: CopyFormat): boolean => {
    if (targets.length === 0) return false;
    const text = formatCopy(format, page, targets, freeze);
    void copyToClipboard(text);
    const firstLine = text.split("\n")[0];
    triggerConfirm(
      format === "short" || format === "full"
        ? `Copied: ${clip(firstLine, 80)}`
        : `Copied ${FORMAT_LABEL[format]} for ${targets.length === 1 ? "1 item" : `${targets.length} items`}`,
    );
    return true;
  };

  copyRef.current = copyAs;
  parentRef.current = handleSelectParent;

  const handleCopyValue = (val: string) => {
    triggerConfirm(`Copied "${clip(val, 25)}"`);
  };

  return (
    <div data-vw-inspect className="pointer-events-none fixed inset-0 z-[9999]">
      {hoverLive && !liveSelected.includes(hoverLive) && <Outline el={hoverLive} tone="hover" />}
      {liveSelected.map((el, i) => (
        <Outline
          key={i}
          el={el}
          tone="selected"
          badge={`#${i + 1}`}
          isPinned={el === pinnedLive}
          isHovered={el === hoverLive}
        />
      ))}
      <aside
        data-vw-inspect
        aria-label="Developer inspect"
        onMouseEnter={() => setHoveredHud(true)}
        onMouseLeave={() => {
          setHoveredHud(false);
          setHudButtonHovered(false);
        }}
        onMouseMove={(e) => {
          const isBtn = Boolean((e.target as Element)?.closest("button, a, input, [role='button']"));
          if (isBtn !== hudButtonHovered) {
            setHudButtonHovered(isBtn);
          }
        }}
        className={`pointer-events-auto fixed top-11 right-3 bottom-3 flex w-(--inspect) flex-col rounded-md border border-line-strong bg-elevated p-3 font-mono text-2xs text-ink-2 transition-opacity duration-150 ${
          !lockFullOpacity && !altHeld && hoveredHud
            ? hudButtonHovered
              ? "opacity-85"
              : "opacity-15 hover:opacity-20"
            : "opacity-100"
        }`}
        style={{ boxShadow: "var(--shadow-float)" }}
      >
        <div className="shrink-0">
          <div className="flex items-center justify-between gap-2 border-b border-line-default pb-2">
            <div className="flex items-center gap-1.5">
              <span className="font-sans text-xs font-semibold text-ink">Developer inspect</span>
              <button
                type="button"
                onClick={() => setLockFullOpacity((v) => !v)}
                title={
                  lockFullOpacity
                    ? "Opacity locked at 100% (Click to allow transparency on hover, or release Alt)"
                    : "Transparency enabled on hover (Click to lock at 100% opacity, or hold Alt)"
                }
                className={`rounded px-1.5 py-0.5 font-sans text-3xs font-medium transition-colors ${
                  lockFullOpacity
                    ? "border border-accent-border bg-accent-muted text-accent"
                    : "border border-line-default bg-surface text-ink-muted hover:text-ink"
                }`}
              >
                {lockFullOpacity ? "Solid" : "Ghost"}
              </button>
            </div>
            <button
              type="button"
              onClick={() => setMultiSelect((v) => !v)}
              title={
                multiSelect
                  ? "Multi-select ON (Clicking elements accumulates them)"
                  : "Multi-select OFF (Click selects single, Shift/Ctrl+Click accumulates)"
              }
              className={`rounded px-1.5 py-0.5 font-sans text-2xs font-semibold transition-colors ${
                multiSelect
                  ? "bg-indicator text-canvas"
                  : "border border-line-default bg-surface text-ink-muted hover:text-ink"
              }`}
            >
              Multi-Select {multiSelect ? "ON" : "OFF"}
            </button>
          </div>

          {freeze && (
            <div className="flex items-center justify-between gap-1.5 border-b border-line-default py-1.5 px-0.5 text-2xs text-ink-2">
              <span className="flex items-center gap-1.5 font-sans">
                <span className="size-1.5 rounded-full bg-indicator" aria-hidden="true" />
                <span>View is a snapshot</span>
              </span>
              <button
                type="button"
                onClick={handleRefreshSnapshot}
                title="Re-capture a fresh snapshot of the app"
                className="rounded border border-line-default bg-surface px-1.5 py-0.5 font-sans text-3xs text-ink-2 hover:bg-hover hover:text-ink"
              >
                Refresh snapshot
              </button>
            </div>
          )}

          {(pinnedLive || liveSelected.length > 0) && (
            <div className="flex items-center justify-between gap-2 pt-2 pb-1">
              <div className="flex items-center gap-1.5">
                {pinnedLive && (
                  <button
                    type="button"
                    disabled={!canStepParent}
                    onClick={() => handleSelectParent()}
                    title="Select the parent element (ArrowUp)"
                    className="rounded border border-line-default bg-surface px-1.5 py-0.5 font-sans text-2xs text-ink-2 hover:bg-hover hover:text-ink disabled:cursor-not-allowed disabled:opacity-40"
                  >
                    Parent
                  </button>
                )}
                {liveSelected.length > 0 && (
                  <button
                    type="button"
                    onClick={handleClear}
                    title="Clear all selected elements"
                    className="rounded border border-line-default bg-surface px-1.5 py-0.5 font-sans text-2xs text-ink-muted hover:bg-hover hover:text-ink"
                  >
                    Clear ({liveSelected.length})
                  </button>
                )}
              </div>
              {pinnedLive && (
                <button
                  type="button"
                  onClick={() => pin(null)}
                  className="font-sans text-xs text-ink-muted hover:text-ink"
                >
                  Unpin
                </button>
              )}
            </div>
          )}

          {targets.length > 0 && (
            <div className="my-1 flex flex-col gap-1.5 border-t border-b border-line-default py-2">
              <div className="flex items-center justify-between gap-2">
                <span className="font-sans text-2xs font-semibold text-ink-2">Copy</span>
                <span className="truncate font-sans text-3xs text-ink-muted">
                  {textTarget
                    ? "Text selection"
                    : `${targets.length} item${targets.length === 1 ? "" : "s"}`}
                  {" · "}Ctrl+C copies the short path
                </span>
              </div>
              <div className="grid grid-cols-2 gap-1.5 font-sans text-2xs">
                <CopyButton primary onClick={() => copyAs("short")} title="Page, region, and the first characters of the text">
                  Short path
                </CopyButton>
                <CopyButton primary onClick={() => copyAs("full")} title="App, page, every region, heading, and element">
                  Full path
                </CopyButton>
              </div>
              <div className="grid grid-cols-3 gap-1.5 font-sans text-2xs">
                <CopyButton onClick={() => copyAs("report")} title="Markdown: page, viewport, theme, then each item's path, selector, styles, and tokens">
                  Report
                </CopyButton>
                <CopyButton onClick={() => copyAs("html")} title="outerHTML, each headed by its full path">
                  HTML
                </CopyButton>
                <CopyButton onClick={() => copyAs("text")} title="The visible text">
                  Text
                </CopyButton>
              </div>
              <p className="break-words select-text font-sans text-2xs text-ink-muted">
                {shortPath(page, (targets.find((target) => target.el === pinnedLive) ?? targets[0]).loc)}
              </p>
            </div>
          )}

          {confirmMessage && (
            <div
              role="status"
              className="my-1 rounded border border-indicator/40 bg-indicator/15 px-2 py-1 text-center font-sans text-2xs font-medium text-indicator"
            >
              {confirmMessage}
            </div>
          )}

          {liveSelected.length > 1 && (
            <div className="flex flex-wrap items-center gap-1 border-b border-line-default py-1.5">
              <span className="mr-0.5 font-sans text-2xs text-ink-muted">Items:</span>
              {liveSelected.map((el, i) => {
                const isPrimary = el === pinnedLive;
                const label = leafLabel(el);
                return (
                  <button
                    key={i}
                    type="button"
                    onClick={() => pin(el)}
                    title={`Inspect #${i + 1}: ${label}`}
                    className={`flex items-center gap-1 rounded px-1.5 py-0.5 font-mono text-2xs transition-colors ${
                      isPrimary
                        ? "border border-indicator bg-indicator/20 font-semibold text-indicator"
                        : "border border-line-default bg-surface text-ink-2 hover:bg-hover hover:text-ink"
                    }`}
                  >
                    <span>#{i + 1}</span>
                    <span className="max-w-28 truncate">{label}</span>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        <div className="min-h-0 overflow-y-auto">
          {info && pinnedLoc ? (
            <InspectBody
              info={info}
              page={page}
              loc={pinnedLoc}
              onSelect={(el) => canSelect(el) && select(el)}
              onCopy={handleCopyValue}
            />
          ) : (
            <p className="pt-2 font-sans text-xs text-ink-muted">
              Hover to outline an element. Click to select it. Ctrl+C copies where it is, ArrowUp selects
              its parent, and Ctrl+Shift+X turns inspect off. With nothing selected, the copies use the
              page text selection.
            </p>
          )}
        </div>
      </aside>
    </div>
  );
}

function InspectBody({
  info,
  page,
  loc,
  onSelect,
  onCopy,
}: {
  info: Inspection;
  page: InspectPage;
  loc: ElementLocation;
  onSelect: (el: HTMLElement) => void;
  onCopy: (value: string) => void;
}) {
  return (
    <div className="pt-2">
      <section aria-label="Location" className="font-sans text-xs">
        <p className="break-words select-text text-ink-muted">{pagePrefix(page)}</p>
        <ol className="flex flex-wrap items-center gap-x-0.5 gap-y-0.5 pt-1">
          {loc.crumbs.map((crumb, i) => (
            <li key={i} className="flex items-center gap-0.5">
              <button
                type="button"
                onClick={() => onSelect(crumb.el)}
                title="Select this region"
                className="rounded px-1 text-ink-2 hover:bg-hover hover:text-ink"
              >
                {crumb.label}
              </button>
              <span aria-hidden="true" className="text-ink-muted">
                ›
              </span>
            </li>
          ))}
          {loc.heading && (
            <li className="flex items-center gap-0.5 px-1 text-ink-muted">
              {loc.heading}
              <span aria-hidden="true">›</span>
            </li>
          )}
          <li className="break-words px-1 font-mono text-2xs font-semibold text-ink">{loc.leaf}</li>
        </ol>
        <p className="break-all pt-1 font-mono text-2xs select-text text-ink-muted">
          <CopySpan value={loc.selector} onCopy={onCopy} />
        </p>
      </section>
      <div className="break-all pt-3 select-text text-ink">
        <CopySpan value={info.tag} onCopy={onCopy} className="font-semibold" />
        {info.id && (
          <CopySpan value={`#${info.id}`} onCopy={onCopy} className="ml-0.5 text-syn-prop" />
        )}
      </div>
      {info.classes && (
        <p className="break-all pt-1 select-text text-ink-muted">
          <CopySpan value={info.classes} onCopy={onCopy} />
        </p>
      )}
      {info.sections.map((section) => (
        <section key={section.title} className="pt-3">
          <h3 className="pb-1 font-sans text-xs font-semibold text-ink-2">{section.title}</h3>
          <dl className="grid grid-cols-[max-content_minmax(0,1fr)] gap-x-3 gap-y-1">
            {section.rows.map((row) => (
              <Fragment key={row.label}>
                <dt className="select-text text-ink-muted">{row.label}</dt>
                <dd className="min-w-0 break-all select-text text-ink-2">
                  <CopySpan value={row.value} onCopy={onCopy} />
                  {row.tokens && <TokenMatch names={row.tokens} onCopy={onCopy} />}
                </dd>
              </Fragment>
            ))}
          </dl>
        </section>
      ))}
      {info.data.length > 0 && (
        <section className="pt-3">
          <h3 className="pb-1 font-sans text-xs font-semibold text-ink-2">Data attributes</h3>
          <dl className="grid grid-cols-[max-content_minmax(0,1fr)] gap-x-3 gap-y-1">
            {info.data.map((d) => (
              <Fragment key={d.name}>
                <dt className="break-all select-text text-ink-muted">
                  <CopySpan value={d.name} onCopy={onCopy} />
                </dt>
                <dd className="min-w-0 break-all select-text text-ink-2">
                  <CopySpan value={d.value || "(empty)"} copyValue={d.value} onCopy={onCopy} />
                </dd>
              </Fragment>
            ))}
          </dl>
        </section>
      )}
    </div>
  );
}

function CopyButton({
  primary = false,
  title,
  onClick,
  children,
}: {
  primary?: boolean;
  title: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      title={title}
      className={`rounded border px-2 py-1 font-medium active:bg-active ${
        primary
          ? "border-accent-border bg-accent-muted text-accent hover:bg-indicator hover:text-canvas"
          : "border-line-default bg-surface text-ink-2 hover:bg-hover hover:text-ink"
      }`}
    >
      {children}
    </button>
  );
}

function CopySpan({
  value,
  copyValue,
  className = "",
  onCopy,
}: {
  value: string;
  copyValue?: string;
  className?: string;
  onCopy: (value: string) => void;
}) {
  const toCopy = copyValue !== undefined ? copyValue : value;
  return (
    <span
      onClick={(e) => {
        const selection = window.getSelection();
        if (selection && selection.toString().length > 0) return;
        e.stopPropagation();
        if (toCopy) {
          copyToClipboard(toCopy);
          onCopy(toCopy);
        }
      }}
      title={`Click to copy: "${toCopy}"`}
      className={`cursor-pointer transition-colors hover:text-ink hover:underline ${className}`}
    >
      {value}
    </span>
  );
}

function TokenMatch({ names, onCopy }: { names: string[]; onCopy: (name: string) => void }) {
  return names.length ? (
    <span className="ml-2 select-text text-syn-type">
      {names.map((name, i) => (
        <span
          key={name}
          onClick={(e) => {
            e.stopPropagation();
            copyToClipboard(name);
            onCopy(name);
          }}
          title={`Click to copy token: "${name}"`}
          className="cursor-pointer hover:underline"
        >
          {name}
          {i < names.length - 1 ? ", " : ""}
        </span>
      ))}
    </span>
  ) : (
    <span className="ml-2 select-text text-ink-muted">no token match</span>
  );
}

/** Bounding box overlay. Renders badge (#1, #2, etc.) for selected items and hover styling. */
function Outline({
  el,
  tone,
  badge,
  isPinned,
  isHovered,
}: {
  el: HTMLElement;
  tone: "hover" | "selected";
  badge?: string;
  isPinned?: boolean;
  isHovered?: boolean;
}) {
  const box = el.getBoundingClientRect();
  const hovering = tone === "hover" || isHovered;
  const badgeOnTop = box.top >= 20;

  return (
    <div
      data-vw-inspect
      className="pointer-events-none fixed"
      style={{
        left: box.left,
        top: box.top,
        width: box.width,
        height: box.height,
        border: hovering
          ? "1.5px solid var(--indicator)"
          : isPinned
            ? "2px solid var(--indicator)"
            : "1.5px dashed var(--focus-ring)",
        background: hovering
          ? "color-mix(in srgb, var(--indicator) 12%, transparent)"
          : isPinned
            ? "color-mix(in srgb, var(--indicator) 8%, transparent)"
            : "color-mix(in srgb, var(--focus-ring) 4%, transparent)",
      }}
    >
      {tone === "hover" && !badge && (
        <span
          className={`absolute left-0 max-w-80 truncate rounded-sm bg-indicator px-1 font-mono text-2xs text-canvas ${
            badgeOnTop ? "-top-4" : "top-0"
          }`}
        >
          {leafLabel(el)}
        </span>
      )}
      {badge && (
        <span
          className={`absolute left-0 flex items-center gap-1 rounded-sm px-1 font-mono text-2xs font-semibold text-canvas ${
            badgeOnTop ? "-top-4" : "top-0"
          } ${isPinned || hovering ? "bg-indicator" : "bg-accent-border"}`}
        >
          <span>{badge}</span>
          <span className="max-w-40 truncate font-normal opacity-90">{leafLabel(el)}</span>
        </span>
      )}
    </div>
  );
}

/**
 * Plural elementsFromPoint ensures that even with transparent overlays, popovers, or outline
 * badges, the first non-inspector target HTMLElement in any modal or chrome is cleanly picked.
 */
function pick(x: number, y: number): HTMLElement | null {
  const elements = document.elementsFromPoint(x, y);
  for (const node of elements) {
    if (!(node instanceof HTMLElement)) continue;
    if (node === document.body || node === document.documentElement) continue;
    if (isInspectChrome(node)) continue;
    if (isSnapshotWrapper(node)) continue;
    return node;
  }
  return null;
}

/** Resolves every color token once per pin. Probing with a span uses the browser's own color parser. */
function tokenIndex(): TokenIndex {
  const root = getComputedStyle(document.documentElement);
  const probe = document.createElement("span");
  probe.style.visibility = "hidden";
  document.body.append(probe);
  const index: TokenIndex = new Map();
  for (const name of COLOR_TOKENS) {
    probe.style.color = "";
    probe.style.color = root.getPropertyValue(name).trim();
    if (!probe.style.color) continue; // Not a color value; nothing to match.
    const resolved = getComputedStyle(probe).color;
    index.set(resolved, [...(index.get(resolved) ?? []), name]);
  }
  probe.remove();
  return index;
}

function colorRow(label: string, value: string, tokens: TokenIndex): Row {
  if (value === "rgba(0, 0, 0, 0)") return { label, value: "transparent" };
  return { label, value, tokens: tokens.get(value) ?? [] };
}

function describeElement(el: HTMLElement, tokens: TokenIndex): Inspection {
  const cs = getComputedStyle(el);
  const box = el.getBoundingClientRect();
  const family = cs.fontFamily.split(",")[0].replace(/["']/g, "").trim();
  const borderRows = parseFloat(cs.borderTopWidth) > 0 ? [colorRow("border", cs.borderTopColor, tokens)] : [];
  return {
    tag: el.tagName.toLowerCase(),
    id: el.id,
    classes: typeof el.className === "string" ? el.className.trim() : "",
    sections: [
      {
        title: "Layout",
        rows: [
          { label: "display", value: cs.display },
          { label: "position", value: cs.position },
          { label: "size", value: `${Math.round(box.width)} × ${Math.round(box.height)}` },
          { label: "x, y", value: `${Math.round(box.left)}, ${Math.round(box.top)}` },
          { label: "padding", value: cs.padding },
          { label: "margin", value: cs.margin },
          { label: "overflow", value: `${cs.overflowX} / ${cs.overflowY}` },
        ],
      },
      {
        title: "Type",
        rows: [
          { label: "family", value: family },
          { label: "size", value: cs.fontSize },
          { label: "weight", value: cs.fontWeight },
          { label: "line", value: cs.lineHeight },
        ],
      },
      {
        title: "Color",
        rows: [colorRow("text", cs.color, tokens), colorRow("fill", cs.backgroundColor, tokens), ...borderRows],
      },
    ],
    data: Array.from(el.attributes)
      .filter((a) => a.name.startsWith("data-") && a.name !== "data-vw-inspect")
      .slice(0, MAX_DATA_ATTRS)
      .map((a) => ({
        name: a.name,
        value: a.value.length > 48 ? `${a.value.slice(0, 45)}...` : a.value,
      })),
  };
}

/* === Location: the page, the region path, and a readable name for each element === */

/** What the app says the person is looking at. An app passes this through `getPage`. */
export interface InspectPage {
  /** App name. Full paths start with it. */
  app?: string;
  /** The page, view, or route, e.g. "Part.Anchored". */
  title: string;
  /** Small facts for reports, e.g. { kind: "class", tab: "2 of 3" }. */
  facts?: Record<string, string>;
}

/** A selected element, or the page text selection when no element is selected. */
interface Target {
  el: HTMLElement;
  loc: ElementLocation;
  selectedText?: string;
}

interface Crumb {
  label: string;
  el: HTMLElement;
}

interface ElementLocation {
  /** Named regions around the element, outermost first. */
  crumbs: Crumb[];
  /** The nearest heading above the element inside its innermost region. */
  heading: string | null;
  /** Role and name, e.g. `button "Copy"`. */
  leaf: string;
  /** The first characters of the element's text, or its name. */
  snippet: string;
  /** A short selector for `document.querySelector`, anchored on an id or label where one is unique. */
  selector: string;
}

const SEP = " › ";
const SNIPPET_CHARS = 48;

/** Roles that name a region of the page. They become path crumbs. */
const REGION_ROLES = new Set([
  "main",
  "navigation",
  "complementary",
  "banner",
  "contentinfo",
  "region",
  "form",
  "search",
  "dialog",
  "alertdialog",
  "menu",
  "listbox",
  "tablist",
  "tabpanel",
  "toolbar",
  "group",
  "grid",
  "tree",
  "table",
]);

/** Landmarks that are worth a crumb even without a name. */
const UNNAMED_REGION_LABELS: Record<string, string> = {
  main: "Main",
  navigation: "Navigation",
  complementary: "Sidebar",
  banner: "Header",
  contentinfo: "Footer",
  dialog: "Dialog",
  alertdialog: "Alert",
};

function fallbackPage(): InspectPage {
  return { title: document.title || `${location.pathname}${location.hash}` || "(untitled page)" };
}

function clean(s: string): string {
  return s.replace(/\s+/g, " ").trim();
}

function clip(s: string, max = SNIPPET_CHARS): string {
  return s.length > max ? `${s.slice(0, max - 1).trimEnd()}…` : s;
}

function isTextEntry(node: Element | null): boolean {
  return (
    node instanceof HTMLElement &&
    node.matches(
      'input:not([type="checkbox"], [type="radio"], [type="range"], [type="button"], [type="submit"], [type="reset"]), textarea, select, [contenteditable]:not([contenteditable="false"])',
    )
  );
}

function fieldHasSelection(node: Element | null): boolean {
  if (!(node instanceof HTMLInputElement || node instanceof HTMLTextAreaElement)) return false;
  try {
    return node.selectionStart !== null && node.selectionStart !== node.selectionEnd;
  } catch {
    return false; // Input types without a text selection throw.
  }
}

function roleOf(el: HTMLElement): string {
  const explicit = el.getAttribute("role");
  if (explicit) return explicit.split(/\s+/)[0];
  const tag = el.tagName.toLowerCase();
  const sectioned = () => Boolean(el.parentElement?.closest("article, aside, main, nav, section"));
  switch (tag) {
    case "main":
      return "main";
    case "nav":
      return "navigation";
    case "aside":
      return "complementary";
    case "header":
      return sectioned() ? "" : "banner";
    case "footer":
      return sectioned() ? "" : "contentinfo";
    case "section":
      return nameOf(el) ? "region" : "";
    case "form":
      return "form";
    case "dialog":
      return "dialog";
    case "button":
      return "button";
    case "a":
      return el.hasAttribute("href") ? "link" : "";
    case "textarea":
      return "textbox";
    case "select":
      return "combobox";
    case "img":
      return "img";
    case "input": {
      const type = (el as HTMLInputElement).type;
      if (type === "checkbox" || type === "radio") return type;
      if (type === "range") return "slider";
      if (type === "search") return "searchbox";
      if (type === "button" || type === "submit" || type === "reset") return "button";
      return "textbox";
    }
    default:
      return /^h[1-6]$/.test(tag) ? "heading" : "";
  }
}

/** The accessible name, without falling back to text content. `data-inspect-name` wins. */
function nameOf(el: HTMLElement): string {
  const explicit = el.getAttribute("data-inspect-name");
  if (explicit) return clean(explicit);
  const aria = el.getAttribute("aria-label");
  if (aria && clean(aria)) return clean(aria);
  const labelledBy = el.getAttribute("aria-labelledby");
  if (labelledBy) {
    const text = clean(
      labelledBy
        .split(/\s+/)
        .map((id) => document.getElementById(id)?.textContent ?? "")
        .join(" "),
    );
    if (text) return text;
  }
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement) {
    const label = clean(el.labels?.[0]?.textContent ?? "");
    if (label) return label;
    if (!(el instanceof HTMLSelectElement) && el.placeholder) return clean(el.placeholder);
  }
  return clean(el.getAttribute("title") ?? el.getAttribute("alt") ?? "");
}

/** Visible text, or a field's value. Password fields never report a value. */
function textOf(el: HTMLElement): string {
  if (el instanceof HTMLInputElement) return el.type === "password" ? "" : clean(el.value);
  if (el instanceof HTMLTextAreaElement) return clean(el.value);
  if (el instanceof HTMLSelectElement) return clean(el.selectedOptions[0]?.text ?? "");
  return clean(el.innerText ?? "");
}

function regionLabel(el: HTMLElement): string | null {
  if (el.hasAttribute("data-inspect-name")) return clip(nameOf(el), 40);
  const role = roleOf(el);
  if (!REGION_ROLES.has(role)) return null;
  const name = nameOf(el);
  if (name) return clip(name, 40);
  return UNNAMED_REGION_LABELS[role] ?? null;
}

/** `button "Copy"`, `searchbox "Search classes…" = "test word"`, `h2 "Properties"`, or a bare tag. */
function leafLabel(el: HTMLElement): string {
  const role = roleOf(el);
  const kind = !role || role === "heading" ? el.tagName.toLowerCase() : role;
  const name = nameOf(el);
  const text = textOf(el);
  if (el.matches("input, textarea, select")) {
    return `${kind}${name ? ` "${clip(name, 32)}"` : ""}${text ? ` = "${clip(text, 32)}"` : ""}`;
  }
  const shown = name || text;
  return shown ? `${kind} "${clip(shown)}"` : kind;
}

function headingBefore(el: HTMLElement, scope: HTMLElement): string | null {
  let best: Element | null = null;
  for (const h of scope.querySelectorAll("h1, h2, h3, h4, h5, h6, [role='heading']")) {
    if (isInspectChrome(h) || h === el || h.contains(el)) continue;
    if (!(h.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING)) break;
    best = h;
  }
  const text = best instanceof HTMLElement ? clean(best.innerText) : "";
  return text ? clip(text, 40) : null;
}

function anchorSelector(el: HTMLElement, tag: string): string | null {
  const scope = (el.closest(SNAPSHOT_CONTAINER) as HTMLElement | null) ?? document;
  const candidates: string[] = [];
  if (el.id) candidates.push(`#${CSS.escape(el.id)}`);
  for (const attr of ["data-inspect-name", "aria-label", "data-section"]) {
    const value = el.getAttribute(attr);
    if (value) candidates.push(`${tag}[${attr}="${value.replace(/["\\]/g, "\\$&")}"]`);
  }
  return (
    candidates.find((sel) => {
      try {
        return scope.querySelectorAll(sel).length === 1;
      } catch {
        return false;
      }
    }) ?? null
  );
}

function cssPath(el: HTMLElement): string {
  const parts: string[] = [];
  for (let n: HTMLElement | null = el; n && n !== document.body && !isSnapshotWrapper(n); n = n.parentElement) {
    const node = n;
    if (node.getAttribute("data-inspect-live-id") === "root" || node.id === "root") {
      parts.unshift("#root");
      break;
    }
    const tag = node.tagName.toLowerCase();
    const anchor = anchorSelector(node, tag);
    if (anchor) {
      parts.unshift(anchor);
      break;
    }
    const same = node.parentElement
      ? Array.from(node.parentElement.children).filter((c) => c.tagName === node.tagName)
      : [];
    parts.unshift(same.length > 1 ? `${tag}:nth-of-type(${same.indexOf(node) + 1})` : tag);
  }
  return parts.join(" > ");
}

function locate(el: HTMLElement): ElementLocation {
  const crumbs: Crumb[] = [];
  for (let n = el.parentElement; n && n !== document.body && !isSnapshotWrapper(n); n = n.parentElement) {
    const label = regionLabel(n);
    if (label) crumbs.unshift({ label, el: n });
  }
  const scope =
    crumbs.length > 0
      ? crumbs[crumbs.length - 1].el
      : (el.closest(SNAPSHOT_CONTAINER) as HTMLElement | null) ?? document.body;
  const heading = headingBefore(el, scope);
  return {
    crumbs,
    heading: heading && !crumbs.some((c) => c.label === heading) ? heading : null,
    leaf: leafLabel(el),
    snippet: clip(textOf(el) || nameOf(el)),
    selector: cssPath(el),
  };
}

function elementTarget(el: HTMLElement): Target {
  return { el, loc: locate(el) };
}

/** The page text selection as a target, unless it sits inside the inspector. */
function textSelectionTarget(): Target | null {
  const sel = window.getSelection();
  if (!sel || sel.isCollapsed || sel.rangeCount === 0) return null;
  const text = clean(sel.toString());
  if (!text) return null;
  const node = sel.getRangeAt(0).commonAncestorContainer;
  const el = node instanceof HTMLElement ? node : node.parentElement;
  if (!el || el === document.body || isInspectChrome(el) || isSnapshotWrapper(el)) return null;
  const loc = locate(el);
  return { el, selectedText: text, loc: { ...loc, leaf: `selection "${clip(text)}"`, snippet: clip(text) } };
}

function pagePrefix(page: InspectPage): string {
  return page.app ? `${page.app}${SEP}${page.title}` : page.title;
}

/** App › Page › every region › nearest heading › element. */
function fullPath(page: InspectPage, loc: ElementLocation): string {
  return [pagePrefix(page), ...loc.crumbs.map((c) => c.label), ...(loc.heading ? [loc.heading] : []), loc.leaf].join(
    SEP,
  );
}

/** Page › innermost region › the first characters of the text. */
function shortPath(page: InspectPage, loc: ElementLocation): string {
  const region = loc.crumbs[loc.crumbs.length - 1]?.label;
  return [page.title, ...(region ? [region] : []), loc.snippet ? `"${loc.snippet}"` : loc.leaf].join(SEP);
}

/** The element's opening tag with long class lists and values shortened. Password values are masked. */
function openingTag(el: HTMLElement): string {
  const tag = el.tagName.toLowerCase();
  const attrs = Array.from(el.attributes)
    .filter((a) => a.name !== "data-vw-inspect" && a.name !== "style")
    .map((a) => {
      let value = a.value;
      if (a.name === "class") {
        const cls = value.split(/\s+/).filter(Boolean);
        value = cls.length > 6 ? `${cls.slice(0, 6).join(" ")} +${cls.length - 6}` : cls.join(" ");
      } else if (a.name === "value" && el instanceof HTMLInputElement && el.type === "password") {
        value = "•••";
      } else {
        value = clip(value, 60);
      }
      return value ? `${a.name}="${value}"` : a.name;
    });
  return `<${tag}${attrs.length ? ` ${attrs.join(" ")}` : ""}>`;
}

/* === Clipboard and copy formats === */

type CopyFormat = "short" | "full" | "report" | "html" | "text";

const FORMAT_LABEL: Record<CopyFormat, string> = {
  short: "short path",
  full: "full path",
  report: "report",
  html: "HTML",
  text: "text",
};

async function copyToClipboard(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.style.position = "fixed";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.focus();
    ta.select();
    document.execCommand("copy");
    ta.remove();
  }
}

function numbered(lines: string[]): string {
  return lines.length === 1 ? lines[0] : lines.map((line, i) => `${i + 1}. ${line}`).join("\n");
}

/** outerHTML with password values removed. */
function safeOuterHtml(el: HTMLElement): string {
  const clone = el.cloneNode(true) as HTMLElement;
  const fields = [clone, ...clone.querySelectorAll("input")].filter(
    (n): n is HTMLInputElement => n instanceof HTMLInputElement && n.type === "password",
  );
  for (const field of fields) field.removeAttribute("value");
  return clone.outerHTML.trim();
}

function rowText(row: Row): string {
  return `${row.label} ${row.value}${row.tokens?.length ? ` (${row.tokens.join(", ")})` : ""}`;
}

function formatReport(page: InspectPage, targets: Target[], tokens: TokenIndex, isFrozen = false): string {
  const facts = Object.entries(page.facts ?? {})
    .map(([k, v]) => `${k} ${v}`)
    .join(", ");
  const env = Array.from(document.documentElement.attributes)
    .filter((a) => a.name.startsWith("data-") && a.value)
    .map((a) => `${a.name.slice(5)} ${a.value}`)
    .join(", ");
  const lines = [
    `## Inspect report: ${pagePrefix(page)}`,
    "",
    `- **Page**: ${pagePrefix(page)}${facts ? ` (${facts})` : ""}`,
    `- **View**: ${isFrozen ? "Snapshot (frozen)" : "Live"}`,
    `- **Viewport**: ${window.innerWidth} × ${window.innerHeight}${env ? `, ${env}` : ""}`,
    `- **Captured**: ${new Date().toISOString()}`,
  ];
  targets.forEach((t, i) => {
    const info = describeElement(t.el, tokens);
    const text = t.selectedText ?? textOf(t.el);
    lines.push("", `### ${i + 1}. ${t.loc.leaf}`, "");
    lines.push(`- **Path**: ${fullPath(page, t.loc)}`);
    lines.push(`- **Selector**: \`${t.loc.selector}\``);
    if (text) lines.push(`- **${t.selectedText ? "Selected text" : "Text"}**: "${clip(text, 200)}"`);
    for (const section of info.sections) lines.push(`- **${section.title}**: ${section.rows.map(rowText).join(" · ")}`);
    if (info.data.length > 0) lines.push(`- **Data**: ${info.data.map((d) => `${d.name}="${d.value}"`).join(" ")}`);
    lines.push(`- **Tag**: \`${openingTag(t.el)}\``);
  });
  return lines.join("\n");
}

function formatCopy(format: CopyFormat, page: InspectPage, targets: Target[], isFrozen = false): string {
  switch (format) {
    case "short":
      return numbered(targets.map((t) => shortPath(page, t.loc)));
    case "full":
      return numbered(targets.map((t) => fullPath(page, t.loc)));
    case "report":
      return formatReport(page, targets, tokenIndex(), isFrozen);
    case "html":
      return targets
        .map((t, i) => `<!-- ${i + 1}. ${fullPath(page, t.loc).replace(/--/g, "- -")} -->\n${safeOuterHtml(t.el)}`)
        .join("\n\n");
    case "text":
      return targets.map((t) => t.selectedText ?? textOf(t.el)).join("\n\n");
  }
}
