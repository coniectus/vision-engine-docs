import { useMemo } from "react";
import { sentence } from "../logic";
import type { Span } from "../markdown";
import { useWords } from "./translator";

const textOf = (spans: Span[]): string => spans.map((s) => ("spans" in s ? textOf(s.spans) : s.t === "ref" ? s.label : s.t === "media" ? "" : s.text)).join("");

/** One line of the documentation without its links, in the language of the reader. */
export function Words({ text, first }: { text: string; first?: boolean }) {
  const line = useMemo(() => (first ? sentence(text) : text), [text, first]);
  const { spans, translated } = useWords(line);
  if (!line) return null;
  return <span translate="no" lang={translated ? undefined : "en"}>{translated ? textOf(spans) : line}</span>;
}
