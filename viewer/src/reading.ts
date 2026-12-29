/** Reads the text of code in a picture. Everything happens in this window, and nothing is kept. */
export interface ReadWord {
  text: string;
  x: number;
  y: number;
  width: number;
  height: number;
}
export interface Picture {
  data: Uint8ClampedArray;
  width: number;
  height: number;
}
/** What a reader of letters offers: a whole page, or a piece with a single sign. */
export type Reader = (picture: Picture, what: "page" | "line" | "sign") => ReadWord[];

const middle = (list: number[]) => [...list].sort((a, b) => a - b)[list.length >> 1] ?? 0;
/** How high a line of letters should be for the reader. */
const LETTERS = 26;
/** Stands where something is in the picture that could not be read. */
export const UNREAD = "?";

/** The letters of a picture without its colors, and where its lines are. */
interface Ink {
  even: Float32Array;
  width: number;
  height: number;
  rows: [number, number][];
  high: number;
  /** Where the script starts, after the numbers of the lines. */
  left: number;
}

/**
 * How strong each pixel is as a letter, whatever the colors of the editor were. A reader drops pale letters such as
 * numbers, so each pixel is measured against the background of its own line and then against the strongest near it.
 */
export function inkOf({ data, width, height }: Picture): Ink {
  const far = new Uint8Array(width * height);
  const lit: boolean[] = [];
  for (let y = 0; y < height; y++) {
    const seen = new Map<number, number>();
    let back = 0;
    let most = 0;
    for (let x = 0; x < width; x++) {
      const i = (y * width + x) * 4;
      const color = (data[i] << 16) | (data[i + 1] << 8) | data[i + 2];
      const n = (seen.get(color) ?? 0) + 1;
      seen.set(color, n);
      if (n > most) [most, back] = [n, color];
    }
    let ink = 0;
    for (let x = 0; x < width; x++) {
      const i = (y * width + x) * 4;
      const d = Math.max(Math.abs(data[i] - (back >> 16)), Math.abs(data[i + 1] - ((back >> 8) & 255)), Math.abs(data[i + 2] - (back & 255)));
      far[y * width + x] = d;
      if (d > STRONG) ink++;
    }
    lit.push(ink > 0 && ink < width * 0.95);
  }
  let rows: [number, number][] = [];
  for (let y = 0, from = -1; y <= height; y++) {
    if (y < height && lit[y]) from = from < 0 ? y : from;
    else if (from >= 0) {
      const last = rows.at(-1);
      if (last && from - last[1] <= 1) last[1] = y;
      else rows.push([from, y]);
      from = -1;
    }
  }
  const high = middle(rows.map(([a, b]) => b - a).filter((n) => n > 4)) || 16;
  // A low dash or the dot of a letter can stand apart from its line, but never as far as the next line does.
  rows = rows.reduce<[number, number][]>((out, row) => {
    const last = out.at(-1);
    const small = (r: [number, number]) => r[1] - r[0] < high * 0.4;
    if (last && row[0] - last[1] < high * 0.3 && (small(row) || small(last)) && row[1] - last[0] < high * 1.6) last[1] = row[1];
    else out.push(row);
    return out;
  }, []);
  const peak = strongest(far, width, height, Math.max(2, Math.round(high * 0.35)));
  const even = new Float32Array(far.length);
  // Weak marks such as the lines that show the indentation stay weak.
  for (let i = 0; i < far.length; i++) even[i] = Math.min(1, far[i] / Math.max(70, peak[i]));
  return { even, width, height, rows, high, left: numbersEnd(far, width, rows, high) };
}
const STRONG = 60;

/**
 * The numbers beside the lines are not part of the script. They are small and often read wrong, so their place tells
 * more than their text: a narrow column at the left in nearly every line, and then nothing for more than a letter.
 */
function numbersEnd(far: Uint8Array, width: number, rows: [number, number][], high: number): number {
  if (rows.length < 3) return 0;
  const used = (x: number) => rows.filter(([a, b]) => { for (let y = a; y < b; y++) if (far[y * width + x] > STRONG) return true; return false; });
  const cell = high * 0.5;
  let from = 0;
  while (from < width && !used(from).length) from++;
  const with_ = new Set<[number, number]>();
  let empty = 0;
  for (let x = from; x < width && x < from + cell * 7; x++) {
    const now = used(x);
    now.forEach((r) => with_.add(r));
    empty = now.length ? 0 : empty + 1;
    if (empty > cell * 1.4) return with_.size >= rows.length * 0.8 && x - empty - from > cell * 0.4 ? x - Math.round(empty / 2) : 0;
  }
  return 0;
}

/** A piece of the picture in black on white, larger, with some room around it. */
function cut(ink: Ink, x0: number, y0: number, x1: number, y1: number, zoom: number) {
  const edge = Math.round(ink.high * zoom * 0.5);
  const [w, h] = [Math.round((x1 - x0) * zoom), Math.round((y1 - y0) * zoom)];
  const wide = w + edge * 2;
  const data = new Uint8ClampedArray(wide * (h + edge * 2) * 4).fill(255);
  for (let y = 0; y < h; y++) {
    const [fy, wy] = weights((y + 0.5) / zoom - 0.5);
    for (let x = 0; x < w; x++) {
      const [fx, wx] = weights((x + 0.5) / zoom - 0.5);
      let v = 0;
      for (let j = 0; j < 4; j++) {
        const row = Math.min(ink.height - 1, Math.max(0, y0 + fy + j)) * ink.width;
        for (let i = 0; i < 4; i++) v += wy[j] * wx[i] * ink.even[row + Math.min(ink.width - 1, Math.max(0, x0 + fx + i))];
      }
      const at = ((y + edge) * wide + x + edge) * 4;
      data[at] = data[at + 1] = data[at + 2] = 255 * (1 - v);
    }
  }
  const back = (w: ReadWord): ReadWord => ({ text: w.text.trim(), x: x0 + (w.x - edge) / zoom, y: y0 + (w.y - edge) / zoom, width: w.width / zoom, height: w.height / zoom });
  return { picture: { data, width: wide, height: h + edge * 2 }, back };
}

/** Pieces beside each other, with their white edges on top of one another. */
function beside(parts: Picture[]): Picture {
  const height = Math.max(...parts.map((p) => p.height));
  const lap = Math.round(height * 0.2);
  const width = parts.reduce((n, p) => n + Math.max(1, p.width - lap), lap);
  const data = new Uint8ClampedArray(width * height * 4).fill(255);
  let left = 0;
  for (const p of parts) {
    for (let y = 0; y < p.height; y++)
      for (let x = 0; x < p.width && left + x < width; x++) {
        const [to, from] = [(y * width + left + x) * 4, (y * p.width + x) * 4];
        for (let c = 0; c < 3; c++) data[to + c] = Math.min(data[to + c], p.data[from + c]);
      }
    left += Math.max(1, p.width - lap);
  }
  return { data, width, height };
}

/** The script in a picture, with its spaces and empty lines. */
export function readCode(picture: Picture, read: Reader, letters = LETTERS): string {
  const ink = inkOf(picture);
  if (!ink.rows.length) return "";
  const zoom = Math.min(5, Math.max(1, letters / ink.high), 6000 / Math.max(ink.width, ink.height));
  const page = cut(ink, ink.left, 0, ink.width, ink.height, zoom);
  const words = read(page.picture, "page").map(page.back).filter((w) => w.text && w.width > 0);
  const long = words.filter((w) => w.text.length >= 4);
  const cell = middle((long.length ? long : words).map((w) => w.width / Math.max(0.8, w.text.length - 0.2))) || ink.high * 0.5;
  const rows = ink.rows.map(([top, bottom]) => ({ top, bottom, words: [] as ReadWord[] }));
  for (const w of words) {
    const at = w.y + w.height / 2;
    const row = rows.reduce((a, b) => (Math.abs((a.top + a.bottom) / 2 - at) <= Math.abs((b.top + b.bottom) / 2 - at) ? a : b));
    row.words.push(w);
  }
  const guides = rows.flatMap((line) => line.words.filter((w) => /^[A-Za-z]{4,9}$/.test(w.text)).map((word) => ({ word, line }))).slice(0, 3);
  for (const row of rows) {
    row.words.sort((a, b) => a.x - b.x);
    // A reader that expects words does not see a sign that stands alone, so it gets a word from the same picture beside it.
    const guided = (from: number, to: number) => {
      const sign = cut(ink, from, row.top, to, row.bottom, zoom).picture;
      for (const { word, line } of guides) {
        const lead = cut(ink, Math.floor(word.x - 1), line.top, Math.ceil(word.x + word.width + 1), line.bottom, zoom).picture;
        const said = read(beside([lead, sign]), "line").map((w) => w.text.trim()).join("");
        if (said.length === word.text.length + 1 && said.startsWith(word.text)) return said.at(-1)!;
      }
      return "";
    };
    for (const [from, to] of missed(ink, row, cell)) {
      const again = (what: "line" | "sign", larger: number) => read(cut(ink, from, row.top, to, row.bottom, zoom * larger).picture, what).map((w) => w.text.trim()).join("");
      const text = signOf(ink, row, from, to, cell) ?? (to - from > cell * 1.6 ? again("line", 1) || again("line", 1.5) : again("sign", 1) || again("sign", 1.6) || again("line", 1.3) || guided(from, to));
      row.words.push({ text: text || UNREAD, x: from, y: row.top, width: to - from, height: row.bottom - row.top });
    }
    row.words.sort((a, b) => a.x - b.x);
  }
  return linesOf(rows.filter((r) => r.words.length), cell);
}

/** Places in a line with letters that no word covers. */
function missed(ink: Ink, row: { top: number; bottom: number; words: ReadWord[] }, cell: number): [number, number][] {
  const out: [number, number][] = [];
  let from = -1;
  let last = -1;
  const close = () => {
    if (from >= 0 && last - from >= cell * 0.15) out.push([from, last + 1]);
    from = -1;
  };
  for (let x = ink.left; x < ink.width; x++) {
    const covered = row.words.some((w) => x > w.x - cell * 0.25 && x < w.x + w.width + cell * 0.25);
    let strong = false;
    if (!covered) for (let y = row.top; y < row.bottom && !strong; y++) strong = ink.even[y * ink.width + x] > 0.6;
    if (strong) {
      if (from < 0) from = x;
      last = x;
    } else if (covered || x - last > cell) close();
  }
  close();
  return out;
}

/** Signs made of lines are what readers skip most, and their shape is plain: `=`, `==`, `-`, `--`. */
function signOf(ink: Ink, row: { top: number; bottom: number }, from: number, to: number, cell: number): string | undefined {
  const bars: [number, number][] = [];
  for (let y = row.top, on = false; y < row.bottom; y++) {
    let n = 0;
    for (let x = from; x < to; x++) if (ink.even[y * ink.width + x] > 0.45) n++;
    const full = n > (to - from) * 0.62;
    if (n && !full) return undefined;
    if (full && !on) bars.push([y, y]);
    if (full) bars.at(-1)![1] = y;
    on = full;
  }
  const count = Math.max(1, Math.round((to - from) / cell + 0.2));
  const thin = bars.every(([a, b]) => b - a < ink.high * 0.25);
  if (!thin || to - from < cell * 0.5) return undefined;
  if (bars.length === 2) return "=".repeat(count);
  const low = bars.length === 1 && bars[0][0] > row.top + (row.bottom - row.top) * 0.8 && row.bottom - row.top > ink.high * 0.7;
  return bars.length === 1 ? (low ? "_" : "-").repeat(count) : undefined;
}

/** Every letter of an editor is as wide as the next, so the gaps say how many spaces there were. */
function linesOf(rows: { top: number; bottom: number; words: ReadWord[] }[], cell: number): string {
  const left = Math.min(...rows.map((r) => r.words[0].x));
  const steps = rows.slice(1).map((r, i) => (r.top + r.bottom - rows[i].top - rows[i].bottom) / 2);
  const pitch = middle(steps.filter((s) => s < Math.min(...steps) * 1.6)) || 1;
  const out: string[] = [];
  rows.forEach((row, i) => {
    // An empty line leaves a hole in the picture.
    if (i) for (let n = Math.round(steps[i - 1] / pitch); n > 1 && n < 12; n--) out.push("");
    let line = "";
    let end = left;
    for (const w of row.words) {
      const gap = Math.round((w.x - end) / cell - (line ? 0.22 : 0.1));
      line += " ".repeat(Math.max(0, gap)) + w.text;
      end = w.x + w.width;
    }
    out.push(tidy(line));
  });
  return out.join("\n");
}

/** Only what cannot be right in a script: marks that no editor writes, a zero with a dot in it, and what Luau does not have. */
export function tidy(line: string): string {
  return line
    .replace(/[“”]/g, '"')
    .replace(/[‘’]/g, "'")
    .replace(/(?<![A-Za-z"'`@])@(?![A-Za-z@])/g, "0")
    .replace(/(\w) ?: ?(?=\w+\()/g, "$1:")
    .replace(/(\w) ?\. ?(?=[A-Za-z_])/g, "$1.")
    // Neither an empty text right before a word nor a lone ~ is Luau.
    .replace(/(?<=[(,=[{]\s*)""(?=\w)/g, '"')
    .replace(/~(?!=)/g, "`");
}

/** Where the numbers stand in a text, so that a person can check them: they are what a reader mixes up. */
export function numbersIn(text: string): { at: number; length: number }[] {
  return [...text.matchAll(/(?<![A-Za-z_\d.])(?:0[xX][\da-fA-F_]+|\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?)/g)].map((m) => ({ at: m.index, length: m[0].length }));
}

/** The four neighbours of a place and how much each counts. */
function weights(at: number): [number, number[]] {
  const from = Math.floor(at);
  const t = at - from;
  return [from - 1, [((-0.5 * t + 1) * t - 0.5) * t, (1.5 * t - 2.5) * t * t + 1, ((-1.5 * t + 2) * t + 0.5) * t, (0.5 * t - 0.5) * t * t]];
}
/** The largest value within reach of each pixel, first along the lines and then across them. */
function strongest(from: Uint8Array, width: number, height: number, reach: number): Uint8Array {
  const pass = (list: Uint8Array, count: number, step: number, lines: number, next: number) => {
    const out = new Uint8Array(list.length);
    for (let l = 0; l < lines; l++)
      for (let i = 0; i < count; i++) {
        let top = 0;
        for (let k = Math.max(0, i - reach); k <= Math.min(count - 1, i + reach); k++) top = Math.max(top, list[l * next + k * step]);
        out[l * next + i * step] = top;
      }
    return out;
  };
  return pass(pass(from, width, 1, height, width), height, width, width, 1);
}

/** Stands in the text for a key that was hidden. */
export const HIDDEN = "[hidden key]";
/** Texts that open an account or a service: a login cookie, a long random word, or what is named as a secret. */
const SECRETS = /_\|WARNING:[^\s"']*|(?<=\b(?:api[_-]?key|secret|password|passwd|token|cookie|authorization)["']?\s*[:=]\s*["'])[^"'\n]{6,}(?=["'])|(?<![\w/+-])(?=[\w/+=.-]*\d)(?=[\w/+=.-]*[A-Za-z])[\w/+=-]{32,}(?:\.[\w/+=.-]+)?/gi;

/** Takes keys out of a text. They come back only when the person asks for them. */
export function hideKeys(text: string): { text: string; keys: string[] } {
  const keys: string[] = [];
  return { text: text.replace(SECRETS, (key) => (keys.push(key), HIDDEN)), keys };
}
/** Puts the keys back where their marks still stand. */
export function showKeys(text: string, keys: string[]): string {
  let at = 0;
  return text.replaceAll(HIDDEN, () => keys[at++] ?? HIDDEN);
}

/** The text in pieces, with what a person should look at: numbers, and marks for what could not be read. */
export function pieces(text: string): { text: string; look?: "number" | "unread" }[] {
  const marks = [
    ...numbersIn(text).map((n) => ({ ...n, look: "number" as const })),
    ...[...text.matchAll(/(?<!\w)\?/g)].map((m) => ({ at: m.index, length: 1, look: "unread" as const })),
  ].sort((a, b) => a.at - b.at);
  const out: ReturnType<typeof pieces> = [];
  let end = 0;
  for (const m of marks) {
    if (m.at > end) out.push({ text: text.slice(end, m.at) });
    out.push({ text: text.slice(m.at, m.at + m.length), look: m.look });
    end = m.at + m.length;
  }
  if (end < text.length) out.push({ text: text.slice(end) });
  return out;
}
