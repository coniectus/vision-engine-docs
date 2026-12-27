/**
 * Shows the app in the chosen language. Views are written in English. A text on the page is replaced only when it is one of
 * the app's own, before it is painted. Names, code and the documentation itself are never touched here.
 */
import { buildLookup, isolated, type Dictionary, type Lookup } from "./dictionary";
import { isRtl } from "./languages";

/** Places that show documentation, names or code. */
const CONTENT = '[translate="no"], code, pre, kbd, svg, textarea, script, style, [data-vw-inspect]';
const FILES = import.meta.glob<Dictionary>(["./strings/*.json", "!./strings/catalog.json", "!./strings/rough.json", "!./strings/names.json"], { import: "default" });
const ATTRIBUTES = ["aria-label", "placeholder", "data-tip", "title", "alt"];

export const interfaceCodes = Object.keys(FILES).map((path) => path.slice("./strings/".length, -".json".length));

let lookup: Lookup | null = null;
let current = "en";
let observer: MutationObserver | null = null;
/** What the app wrote, and what stands there now instead. */
const originals = new WeakMap<Text, string>();
const written = new WeakMap<Text, string>();
const attributes = new WeakMap<Element, Record<string, { from: string; to: string }>>();

/** One of the app's own texts in the language of the interface, for places outside the page. */
export const say = (text: string) => lookup?.(text) ?? text;

function put(node: Text, text: string) {
  written.set(node, text);
  if (node.data !== text) node.data = text;
}
function sourceOf(node: Text) {
  if (written.get(node) !== node.data) {
    originals.set(node, node.data);
    written.delete(node);
  }
  return originals.get(node) ?? node.data;
}

function texts(parent: Node) {
  const nodes: Text[] = [];
  let only = true;
  for (let child = parent.firstChild; child; child = child.nextSibling)
    if (child.nodeType === Node.TEXT_NODE) nodes.push(child as Text);
    else only = false;
  if (!nodes.length) return;
  const sources = nodes.map(sourceOf);
  // A sentence with a number in it is several texts on the page and one in the list.
  if (only && nodes.length > 1) {
    const whole = lookup?.(sources.join(""));
    if (whole) return nodes.forEach((node, i) => put(node, i ? "" : whole));
  }
  nodes.forEach((node, i) => {
    const into = lookup?.(sources[i]);
    if (into) put(node, into);
    else if (written.has(node)) put(node, sources[i]);
  });
}

function names(el: Element) {
  for (const name of ATTRIBUTES) {
    const now = el.getAttribute(name);
    if (!now) continue;
    const kept = attributes.get(el) ?? {};
    const from = kept[name]?.to === now ? kept[name].from : now;
    const to = lookup?.(from) ?? from;
    if (to !== from) {
      kept[name] = { from, to };
      attributes.set(el, kept);
    }
    if (to !== now) el.setAttribute(name, to);
  }
}

function walk(root: Element) {
  if (root.closest(CONTENT)) return;
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT, (node) => ((node as Element).matches(CONTENT) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT));
  for (let node: Node | null = root; node; node = walker.nextNode()) {
    names(node as Element);
    texts(node);
  }
}

function changed(records: MutationRecord[]) {
  const parents = new Set<Element>();
  for (const { type, target, addedNodes } of records) {
    if (type === "attributes") {
      const el = target as Element;
      if (!el.closest(CONTENT)) names(el);
      continue;
    }
    if (type === "characterData" && written.get(target as Text) === (target as Text).data) continue;
    const parent = type === "characterData" ? target.parentElement : (target as Element);
    if (parent) parents.add(parent);
    for (const node of addedNodes) if (node instanceof Element && node.isConnected) walk(node);
  }
  for (const parent of parents) if (parent.isConnected && !parent.closest(CONTENT)) texts(parent);
}

export async function showInterface(code: string): Promise<void> {
  if (code === current) return;
  current = code;
  let next: Lookup | null = null;
  try {
    const load = FILES[`./strings/${code}.json`];
    next = load ? buildLookup(await load()) : null;
  } catch {
    // The interface stays in English.
  }
  if (current !== code) return;
  const words = next;
  lookup = words && isRtl(code) ? (text) => {
    const into = words(text);
    return into && isolated(into);
  } : words;
  observer?.disconnect();
  observer = null;
  const root = document.documentElement;
  root.lang = next ? code : "en";
  root.dir = next && isRtl(code) ? "rtl" : "ltr";
  walk(document.body);
  if (!next) return;
  // Runs after a view changed and before it is painted.
  observer = new MutationObserver(changed);
  observer.observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRIBUTES });
}

/** For dates and numbers. A code of the interface that the system does not know falls back to its own choice. */
export function shownLocale(): string | undefined {
  if (current === "en") return undefined;
  try {
    return Intl.getCanonicalLocales(current)[0];
  } catch {
    return undefined;
  }
}
