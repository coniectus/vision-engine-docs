import { useMemo, type ReactNode } from "react";
import { useWords } from "./language/translator";
import { call, host, message } from "./api";
import { MediaItem } from "./Stage";
import { pageRef, parse, type Block, type Span } from "./markdown";
import { Code, Icon, useUI } from "./ui";

/** Pages of the documentation open here. Other addresses leave the app only for Roblox and are copied otherwise. */
function useFollow() {
  const { toast, copy, open } = useUI();
  return async (href: string) => {
    const ref = pageRef(href);
    if (ref) {
      const read = (name: string) => call("entry", { kind: ref.kind, name }).catch(() => null);
      // The first page of a folder is its index.
      const entry = (await read(ref.name)) ?? (ref.kind === "guide" ? await read(`${ref.name}/index`) : null);
      if (entry) return open({ ...ref, name: entry.name });
    }
    if (host.canOpen(href)) host.link(href).catch((e) => toast({ text: message(e), tone: "bad" }));
    else copy(href, "Link copied");
  };
}

function resolve(href: string, base?: string): string | null {
  if (href.startsWith("#")) return null;
  try {
    const page = (base || "https://create.roblox.com/docs/").replace(/(?:\/index)?\.md$/, "");
    return new URL(href.replace(/(?:\/index)?\.md(?=[#?]|$)/, ""), page).href;
  } catch {
    return null;
  }
}

export function Inline({ text, base }: { text: string; base?: string }) {
  const { spans } = useWords(text);
  const { open, route } = useUI();
  const follow = useFollow();
  const draw = (spans: Span[]): ReactNode[] =>
    spans.map((s, i) => {
      switch (s.t) {
        case "text":
          return s.text;
        case "code":
          return <code key={i}>{s.text}</code>;
        case "strong":
          return <strong key={i}>{draw(s.spans)}</strong>;
        case "em":
          return <em key={i}>{draw(s.spans)}</em>;
        case "media":
          return <MediaItem key={i} media={s.media} />;
        case "ref":
          // A page that names itself needs no way to itself.
          if (route.page === "entry" && !s.ref.member && s.ref.kind === route.ref?.kind && s.ref.name === route.ref.name) return s.label;
          return <button type="button" key={i} className="link" data-ui="doc-link" data-ref={JSON.stringify(s.ref)} onClick={() => open(s.ref)}>{s.label}</button>;
        case "link": {
          // Something to play or enlarge is no link itself.
          if (s.spans.some((x) => x.t === "media")) return draw(s.spans);
          const inner = s.spans.find((x) => x.t === "ref");
          if (inner?.t === "ref") return <button type="button" key={i} className="link" data-ui="doc-link" onClick={() => open(inner.ref)}>{inner.label}</button>;
          const url = resolve(s.href, base);
          return url ? <button type="button" key={i} className={pageRef(url) ? "link" : "link web"} data-ui={pageRef(url) ? "doc-link" : "web-link"} data-name={url} onClick={() => void follow(url)}>{draw(s.spans)}</button> : <span key={i}>{draw(s.spans)}</span>;
        }
      }
    });
  return <>{draw(spans)}</>;
}

function Blocks({ blocks, base }: { blocks: Block[]; base?: string }) {
  return (
    <>
      {blocks.map((b, i) => {
        switch (b.t) {
          case "p":
            return <p key={i}><Inline text={b.text} base={base} /></p>;
          case "h":
            return b.level <= 2 ? <h2 key={i}><Inline text={b.text} base={base} /></h2> : <h3 key={i}><Inline text={b.text} base={base} /></h3>;
          case "code":
            return <Code key={i} text={b.code} language={b.language} />;
          case "list": {
            const items = b.items.map((item, j) => <li key={j}>{item.length === 1 && item[0].t === "p" ? <Inline text={item[0].text} base={base} /> : <Blocks blocks={item} base={base} />}</li>);
            return b.ordered ? <ol key={i}>{items}</ol> : <ul key={i}>{items}</ul>;
          }
          case "note":
            if (b.tone === "quote") return <blockquote key={i}><Blocks blocks={b.blocks} base={base} /></blockquote>;
            return (
              <div key={i} className={`note ${b.tone}`} role="note">
                <Icon name={b.tone === "success" ? "check" : "alert"} />
                <div><Blocks blocks={b.blocks} base={base} /></div>
              </div>
            );
          case "table":
            return (
              <div key={i} className="sheet-room" tabIndex={0} role="region" aria-label={b.head.join(", ") || "Table"}>
                <table>
                  {b.head.length > 0 && <thead><tr>{b.head.map((c, j) => <th key={j} scope="col"><Inline text={c} base={base} /></th>)}</tr></thead>}
                  <tbody>{b.rows.map((r, j) => <tr key={j}>{r.map((c, k) => <td key={k}><Inline text={c} base={base} /></td>)}</tr>)}</tbody>
                </table>
              </div>
            );
        }
      })}
    </>
  );
}

export function Prose({ text, base }: { text: string; base?: string }) {
  const page = useMemo(() => parse(text), [text]);
  return <div className="prose" translate="no"><Blocks blocks={page.blocks} base={base} /></div>;
}
