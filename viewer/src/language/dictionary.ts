/** Finds the app's own texts in the chosen language. It knows nothing about the page. */

/** An English text, with {0} for each changing part, and the same in another language. */
export type Dictionary = Readonly<Record<string, string>>;
export type Lookup = (text: string) => string | null;

const LIMIT = 6000;
const HOLE = /\{\d\}/;
const literal = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

interface Pattern {
  test: RegExp;
  holes: string[];
  into: string;
  weight: number;
}

/** A plain text is one read of a map. One with holes is found by its first or last word, so few are tried. */
export function buildLookup(dictionary: Dictionary): Lookup {
  const exact = new Map<string, string>();
  const byFirst = new Map<string, Pattern[]>();
  const byLast = new Map<string, Pattern[]>();
  const file = (index: Map<string, Pattern[]>, word: string, pattern: Pattern) => void (index.get(word)?.push(pattern) ?? index.set(word, [pattern]));
  for (const [source, into] of Object.entries(dictionary)) {
    if (!HOLE.test(source)) {
      exact.set(source, into);
      continue;
    }
    const parts = source.split(/\{(\d)\}/);
    const test = parts.map((part, i) => (i % 2 ? "(.+?)" : literal(part))).join("");
    const pattern = { test: new RegExp(`^${test}$`, "s"), holes: parts.filter((_, i) => i % 2), into, weight: source.length };
    const first = /^[^\s{]+(?=\s)/.exec(source)?.[0];
    const last = /(?<=\s)[^\s}]+$/.exec(source)?.[0];
    if (first) file(byFirst, first, pattern);
    else if (last) file(byLast, last, pattern);
    else file(byFirst, "", pattern);
  }
  for (const index of [byFirst, byLast]) for (const list of index.values()) list.sort((a, b) => b.weight - a.weight);

  /** What fills a hole can be a word of the app too, such as "classes". */
  const word = (text: string) => exact.get(text) ?? exact.get(text[0]?.toUpperCase() + text.slice(1))?.toLowerCase() ?? text;
  const find = (text: string): string | null => {
    const whole = exact.get(text);
    if (whole !== undefined) return whole;
    if (text.length > 600) return null;
    const words = text.split(" ");
    for (const list of [byFirst.get(words[0]), byLast.get(words[words.length - 1]), byFirst.get("")])
      for (const { test, holes, into } of list ?? []) {
        const found = test.exec(text);
        if (found) return into.replace(/\{(\d)\}/g, (_, hole) => word(found[holes.indexOf(hole) + 1] ?? ""));
      }
    return null;
  };
  const cache = new Map<string, string | null>();
  return (raw) => {
    const known = cache.get(raw);
    if (known !== undefined) return known;
    const text = raw.replace(/\s+/g, " ").trim();
    let answer = text.length > 1 ? find(text) : null;
    if (answer === null && text.includes(", ")) {
      const parts = text.split(", ").map(find);
      if (parts.every((part) => part !== null)) answer = parts.join(", ");
    }
    // The space around a text belongs to the layout.
    if (answer !== null) answer = /^\s*/.exec(raw)![0] + answer + /\s*$/.exec(raw)![0];
    if (cache.size >= LIMIT) cache.clear();
    cache.set(raw, answer);
    return answer;
  };
}

/** Keeps a path, a size or an English name in one piece inside a text that runs from right to left. */
export const isolated = (text: string) => text.replace(/[\w.\/\\:+-]*\w(?: [\w.\/\\:+-]*\w)*/g, (run) => (/[A-Za-z]/.test(run) ? `\u2066${run}\u2069` : run));
