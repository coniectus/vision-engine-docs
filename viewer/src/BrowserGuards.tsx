/* ---------- Native shortcuts ---------- */

/** What a native browser chord becomes. The classifier returns `null` when the key is not ours. */
export type NativeShortcutAction =
  | "downloads"
  | "print"
  | "find"
  | "back"
  | "forward"
  | "blocked";

/** The KeyboardEvent fields the classifier reads. Structural, so it runs without a DOM. */
export interface ShortcutChord {
  key: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

export function classifyNativeShortcut(e: ShortcutChord): NativeShortcutAction | null {
  const key = e.key.toLowerCase();
  // DevTools stay reachable: F12 and Ctrl+Shift+I/J/C pass through.
  if (key === "f12") return null;
  // Alt chords are not ours except Alt+Left / Alt+Right (in-app history navigation).
  const command = (e.ctrlKey || e.metaKey) && !e.altKey;
  if (command && e.shiftKey && (key === "i" || key === "j" || key === "c")) return null;

  if (key === "browserback") return "back";
  if (key === "browserforward") return "forward";
  if (e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey) {
    if (key === "arrowleft") return "back";
    if (key === "arrowright") return "forward";
  }
  if (key === "f3") return "find";
  if (key === "f5" || key === "f7") return "blocked";

  if (!command) return null;
  if (key === "tab" || key === "pagedown" || key === "pageup") return "blocked";

  switch (key) {
    case "j":
      return "downloads";
    case "p":
      return "print";
    case "f":
    case "g":
      return "find";
    case "t":
    case "w":
    case "r":
    case "s":
    case "u":
      return "blocked";
    default:
      return null;
  }
}

/* ---------- Input-box actions ---------- */

export type NoticeTone = "ok" | "err";
export interface Notice {
  tone: NoticeTone;
  text: string;
}
export type Notify = (text: string, tone: NoticeTone) => void;

/** One entry of a themed context menu. */
export interface MenuItem {
  label: string;
  shortcut?: string;
  danger?: boolean;
  disabled?: boolean;
  onSelect: () => void;
}
export type MenuEntry = MenuItem | "separator";

const TEXT_INPUT_TYPES = new Set(["text", "search", "url", "tel", "email", "password", "number"]);

/** Where the input menu acts: a text field, or a contenteditable host. */
export type EditableTarget =
  | { kind: "field"; el: HTMLInputElement | HTMLTextAreaElement }
  | { kind: "rich"; el: HTMLElement };

/** Resolves a right-click target to an editable place. `null` means an ordinary surface. */
export function editableTargetOf(target: EventTarget | null): EditableTarget | null {
  if (target instanceof HTMLTextAreaElement) return { kind: "field", el: target };
  if (target instanceof HTMLInputElement) {
    // `type` is normalized by the DOM, so unknown types arrive as "text".
    return TEXT_INPUT_TYPES.has(target.type) ? { kind: "field", el: target } : null;
  }
  if (target instanceof HTMLElement && target.isContentEditable) {
    const host = target.closest<HTMLElement>('[contenteditable]:not([contenteditable="false"])');
    return host ? { kind: "rich", el: host } : null;
  }
  return null;
}

const isSecret = (t: EditableTarget) => t.kind === "field" && t.el.type === "password";
const isLocked = (t: EditableTarget) => t.kind === "field" && (t.el.readOnly || t.el.disabled);

function selectedText(t: EditableTarget): string {
  if (t.kind === "field") {
    const { selectionStart: start, selectionEnd: end, value } = t.el;
    return start !== null && end !== null && end > start ? value.slice(start, end) : "";
  }
  const sel = window.getSelection();
  if (!sel || sel.isCollapsed || !t.el.contains(sel.anchorNode)) return "";
  return sel.toString();
}

function setFieldValue(el: HTMLInputElement | HTMLTextAreaElement, next: string, caret: number): void {
  // The native setter bypasses React's value tracker, so the input event reaches controlled fields.
  const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
  if (setter) setter.call(el, next);
  else el.value = next;
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.focus();
  try {
    el.setSelectionRange(caret, caret);
  } catch {
    /* number and email inputs have no caret */
  }
}

/** Replaces the selection, or inserts at the caret when nothing is selected. */
function replaceSelection(t: EditableTarget, text: string): void {
  if (t.kind === "rich") {
    t.el.focus();
    if (text) document.execCommand("insertText", false, text);
    else document.execCommand("delete");
    return;
  }
  const { value } = t.el;
  const start = t.el.selectionStart ?? value.length;
  const end = t.el.selectionEnd ?? value.length;
  setFieldValue(t.el, value.slice(0, start) + text + value.slice(end), start + text.length);
}

function selectAllIn(t: EditableTarget): void {
  t.el.focus();
  if (t.kind === "field") {
    t.el.select();
    return;
  }
  const range = document.createRange();
  range.selectNodeContents(t.el);
  const sel = window.getSelection();
  sel?.removeAllRanges();
  sel?.addRange(range);
}

async function writeClipboard(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

async function readClipboard(): Promise<string | null> {
  try {
    return await navigator.clipboard.readText();
  } catch {
    return null;
  }
}

/** Actions behind the input menu. Each re-checks its own preconditions when it runs. */
export const inputActions = {
  /** Copies the selection, then removes it. A failed copy removes nothing. */
  async cut(t: EditableTarget, notify?: Notify): Promise<void> {
    if (isLocked(t) || isSecret(t)) return;
    const text = selectedText(t);
    if (!text) return;
    if (!(await writeClipboard(text))) {
      notify?.("The clipboard is in use. Nothing was cut.", "err");
      return;
    }
    // Remove only the text that was copied. The selection may have moved during the await.
    if (selectedText(t) === text) {
      replaceSelection(t, "");
      notify?.("Cut", "ok");
    } else {
      notify?.("Copied. The selection had changed, so nothing was removed.", "ok");
    }
  },
  /** Copies the selection. Password fields never copy. */
  async copy(t: EditableTarget, notify?: Notify): Promise<void> {
    const text = isSecret(t) ? "" : selectedText(t);
    if (!text) return;
    const ok = await writeClipboard(text);
    notify?.(
      ok ? "Selection copied" : "The clipboard is in use. Nothing was copied.",
      ok ? "ok" : "err",
    );
  },
  /** Inserts clipboard text in place of the selection. */
  async paste(t: EditableTarget, notify?: Notify): Promise<void> {
    if (isLocked(t)) return;
    const clip = await readClipboard();
    if (clip === null) notify?.("Paste with Ctrl+V here.", "err");
    else if (clip) replaceSelection(t, clip);
  },
  selectAll(t: EditableTarget): void {
    selectAllIn(t);
  },
  /** Empties the field. Read-only fields are left alone. */
  clear(t: EditableTarget): void {
    if (isLocked(t)) return;
    if (t.kind === "field") {
      setFieldValue(t.el, "", 0);
    } else {
      selectAllIn(t);
      document.execCommand("delete");
    }
  },
};

/**
 * The input-box menu: Cut · Copy · Paste, then Select All · Clear Input. Entries are built when the
 * menu opens, so `disabled` reflects the state at that moment.
 */
export function inputMenuItems(t: EditableTarget, notify?: Notify): MenuEntry[] {
  const locked = isLocked(t);
  const secret = isSecret(t);
  const hasSelection = selectedText(t) !== "";
  const empty = t.kind === "field" ? t.el.value === "" : (t.el.textContent ?? "") === "";
  return [
    {
      label: "Cut",
      shortcut: "Ctrl+X",
      disabled: locked || secret || !hasSelection,
      onSelect: () => void inputActions.cut(t, notify),
    },
    {
      label: "Copy",
      shortcut: "Ctrl+C",
      disabled: secret || !hasSelection,
      onSelect: () => void inputActions.copy(t, notify),
    },
    {
      label: "Paste",
      shortcut: "Ctrl+V",
      disabled: locked,
      onSelect: () => void inputActions.paste(t, notify),
    },
    "separator",
    {
      label: "Select All",
      shortcut: "Ctrl+A",
      disabled: empty,
      onSelect: () => inputActions.selectAll(t),
    },
    {
      label: "Clear Input",
      danger: true,
      disabled: locked || empty,
      onSelect: () => inputActions.clear(t),
    },
  ];
}

