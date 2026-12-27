/** What a page can show beside text: which addresses are trusted, what they are and how they are counted. No DOM. */

export type MediaKind = "picture" | "animation" | "video" | "sound" | "youtube";
export interface Media {
  kind: MediaKind;
  /** Where it loads from. */
  address: string;
  /** What a browser opens for it. */
  page: string;
  /** Empty when the documentation says nothing about it. */
  caption: string;
  /** The page says the caption itself, right after it. */
  beside?: boolean;
}

export const FILES = "https://prod.docsiteassets.roblox.com";
export const YOUTUBE = "https://www.youtube-nocookie.com";
const ENDINGS: Record<string, MediaKind> = {
  png: "picture", jpg: "picture", jpeg: "picture", webp: "picture", svg: "picture", gif: "animation",
  mp4: "video", webm: "video", mov: "video", mp3: "sound", ogg: "sound", wav: "sound", m4a: "sound",
};
export const WORDS: Record<MediaKind, [one: string, many: string]> = {
  picture: ["picture", "pictures"],
  animation: ["animated picture", "animated pictures"],
  video: ["video", "videos"],
  sound: ["sound", "sounds"],
  youtube: ["YouTube video", "YouTube videos"],
};

/** Nothing for an address of any other host, however alike it looks. */
export function mediaOf(address: string, caption = "", beside = false): Media | undefined {
  const media = found(address, caption);
  return media && beside ? { ...media, beside } : media;
}
function found(address: string, caption: string): Media | undefined {
  if (!URL.canParse(address)) return undefined;
  const url = new URL(address);
  if (url.username || url.password) return undefined;
  if (url.origin === YOUTUBE) {
    const id = /^\/embed\/([\w-]{11})$/.exec(url.pathname)?.[1];
    return id ? { kind: "youtube", address: `${YOUTUBE}/embed/${id}?rel=0`, page: `https://www.youtube.com/watch?v=${id}`, caption } : undefined;
  }
  const kind = url.origin === FILES && url.pathname.startsWith("/assets/") ? ENDINGS[/\.(\w+)$/.exec(url.pathname)?.[1].toLowerCase() ?? ""] : undefined;
  return kind && { kind, address: url.href, page: url.href, caption };
}

/** Marks a medium whose name is the text after it. */
export const BESIDE = ' "caption")';
const MARKED = String.raw`!\[\]\(https:[^\s()]{1,3000} "caption"\)`;
const SAID = String.raw`\*[^*\n]+\*`;
const wordsOf = (text: string) => text.replace(/`([^`]*)`/g, (_, code) => code.split("|").at(-1).replace(/^(?:Class|Enum|Datatype|Library|Global)\./, "")).replace(/[[\]*_`\\]/g, "").trim();
/** Code, a row of words that each stand above their medium, or one medium with the words after it. */
const NAMED = new RegExp(String.raw`^[ \t]*(\x60{3}|~~~)[^]*?^[ \t]*\1|(?<!"caption"\)\s*)((?:^${SAID}\s+${MARKED}\s*)+)|!\[\](?=\(https:[^\s()]{1,3000} "caption"\)(?:\s|<br>|>)*((?:\x60[^\x60\n]*\x60|[^\x60\n|]){0,600}))`, "gm");
const NEXT_SAID = new RegExp(`^${SAID}\\s`);
/** Gives such media the text beside them as their words. Code stays as it is. */
export const named = (text: string) => {
  if (!text.includes(BESIDE)) return text;
  return text.replace(NAMED, (all, fence?: string, row?: string, after = "", at = 0) => {
    if (fence) return all;
    if (!row) return /^#{1,6}\s/.test(after) ? "![]" : `![${wordsOf(after.split("<br>")[0])}]`;
    // Words after the last medium as well mean that the first words belong to the text before.
    const above = !NEXT_SAID.test(text.slice(at + all.length));
    const parts = [...row.matchAll(new RegExp(`(${SAID})(\\s+)${MARKED}`, "g"))].map((m) => m[1]);
    let i = 0;
    return row.replace(/!\[\]\(/g, () => `![${wordsOf(parts[above ? i++ : ++i] ?? NEXT_SAID.exec(text.slice(at + all.length))?.[0] ?? "")}](`);
  });
};

/** The media of texts, each address once. */
export function mediaIn(texts: string[]): Media[] {
  const found = new Map<string, Media>();
  for (const text of texts)
    for (const m of named(text ?? "").replace(/^\s*(```|~~~)[^]*?^\s*\1/gm, "").matchAll(/!\[([^[\]]{0,2000})\]\((https:[^\s()]{1,3000})( "[^"\n]*")?\)/g)) {
      const media = mediaOf(m[2], m[1], m[3] === ' "caption"');
      if (media && !found.has(media.address)) found.set(media.address, media);
    }
  return [...found.values()];
}

/** "3 pictures, 1 video" */
export function counted(list: Media[]): string {
  return (Object.keys(WORDS) as MediaKind[])
    .map((kind) => [kind, list.filter((m) => m.kind === kind).length] as const)
    .filter(([, n]) => n)
    .map(([kind, n]) => `${n} ${WORDS[kind][n === 1 ? 0 : 1]}`)
    .join(", ");
}

export const wordOf = ({ kind }: Media) => WORDS[kind][0][0].toUpperCase() + WORDS[kind][0].slice(1);
export const nameOf = (m: Media) => m.caption || (m.kind === "picture" || m.kind === "animation" ? "Picture without description" : wordOf(m));

/* ---------- Settings ---------- */

export interface MediaSettings {
  show: boolean;
  pictures: boolean;
  animations: boolean;
  videos: boolean;
  sounds: boolean;
  youtube: boolean;
}
export const FILTERS: Record<MediaKind, Exclude<keyof MediaSettings, "show">> = { picture: "pictures", animation: "animations", video: "videos", sound: "sounds", youtube: "youtube" };
export const mediaSettings = (saved?: Partial<MediaSettings>): MediaSettings => ({ show: false, pictures: true, animations: true, videos: true, sounds: true, youtube: false, ...saved });

/** `once` is the choice for the open page. It never includes YouTube. */
export const visible = (kind: MediaKind, set: MediaSettings, once: boolean) => (once && kind !== "youtube") || (set.show && set[FILTERS[kind]]);

/* ---------- The small window ---------- */

export type Corner = "tl" | "tr" | "bl" | "br";
export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}
/** The corner of `room` that is closest to the middle of a window. */
export function nearest(room: Box, x: number, y: number): Corner {
  return `${y < room.top + room.height / 2 ? "t" : "b"}${x < room.left + room.width / 2 ? "l" : "r"}` as Corner;
}
/** The corners one after the other, clockwise. */
export const following = (corner: Corner): Corner => ({ tl: "tr", tr: "br", br: "bl", bl: "tl" } as const)[corner];

/** The width of the small window. Large text needs room for its buttons, and the player of YouTube at least 200 by 200. */
export function smallWidth(kind: MediaKind, scale: number): number {
  return Math.round(kind === "youtube" ? Math.max(356, 56 + 200 * scale) : kind === "sound" ? 100 + 200 * scale : Math.max(300, 56 + 188 * scale));
}

/* ---------- Playing ---------- */

export const limited = (value: number, low: number, high: number) => Math.max(low, Math.min(high, value));
/** 0:07 */
export const clock = (at: number) => `${Math.floor(at / 60)}:${String(Math.floor(at % 60)).padStart(2, "0")}`;

/** The loudest moment of each part of a sound, compared with the loudest of all. Nothing for silence. */
export function peaksOf(channels: Float32Array[], count: number): number[] | undefined {
  const size = channels[0]?.length ?? 0;
  if (!size) return undefined;
  const peaks = Array.from({ length: count }, (_, i) => {
    let most = 0;
    for (const samples of channels) for (let at = Math.floor((i * size) / count), end = Math.max(at + 1, Math.floor(((i + 1) * size) / count)); at < end; at++) most = Math.max(most, Math.abs(samples[at] ?? 0));
    return most;
  });
  const top = Math.max(...peaks);
  return top ? peaks.map((peak) => peak / top) : undefined;
}
