import type { Ref, WebAction, WebField, WebItem, Who } from "./api";
import { Words } from "./language/Words";
import { amount } from "./logic";
import { Button, Capped, Code, Icon, Segments, useData, useUI, Waiting, walk } from "./ui";
import { CODES, codesFor, rateWeb, type CodeName } from "./webcode";

const WHO = [["game", "From a game"], ["key", "With a key"], ["open", "Without a key"], ["login", "Login only"], ["all", "All"]] as const;
const FROM_GAME: Record<Who, string> = {
  game: "Yes, with a key kept in Secrets",
  key: "No. Call it from your own server or computer",
  open: "No. Call it from your own server or computer",
  login: "No",
  unsaid: "Roblox does not say",
};
const STAGE: Record<string, string> = { stable: "Stable", beta: "Beta, may still change", experimental: "Experimental, may change or go away" };

const fits = (it: WebItem, words: string[]) => {
  const text = `${it.title} ${it.address} ${it.group}`.toLowerCase();
  return words.every((w) => text.includes(w));
};

/** What only looks comes first, what deletes last. */
const LAST = ["GET", "POST", "PUT", "PATCH", "DELETE"];
/** The list below the kinds of the library. */
export function WebList() {
  const { route, patch, go } = useUI();
  const read = useData("web.list", {});
  const who = route.who ?? "game";
  const words = (route.filter ?? "").toLowerCase().split(/\s+/).filter(Boolean);
  const found = read.data?.items.filter((it) => fits(it, words)) ?? [];
  const few = found.filter((it) => who === "all" || it.who === who);
  const items = words.length ? rateWeb(few, words) : few
    .sort((a, b) => a.group.localeCompare(b.group) || Number(a.deprecated) - Number(b.deprecated) || LAST.indexOf(a.method) - LAST.indexOf(b.method));
  const others = found.length - items.length;
  return (
    <div className="web-list" onKeyDown={(e) => walk(e, '[data-ui="web-item"]')}>
      <Segments label="Who can use it" id="who" value={who} options={WHO} pick={(w) => patch({ who: w, open: [] })} />
      <Waiting of={read} rows={12} />
      {read.data && !read.data.items.length && <p className="empty" data-ui="web-empty">No addresses yet. They come with the next update.</p>}
      {read.data && read.data.items.length > 0 && !items.length && (
        <div className="empty" data-ui="web-none">
          <p>Nothing here fits “{route.filter?.trim()}”.</p>
          {others > 0 && <Button className="button" data-ui="web-all" onClick={() => patch({ who: "all" })}>Show {amount(others, "result")} from the other groups</Button>}
        </div>
      )}
      <div className="rows">
        <Capped name={`web:${who}`} items={items} limit={120}>
          {(it, i) => (
            <div className="web-part" key={it.id}>
              {!words.length && it.group !== items[i - 1]?.group && <h2><Words text={it.group} /></h2>}
              <button type="button" className="row web" data-ui="web-item" data-name={it.id} onClick={() => go({ ...route, web: it.id, open: [] })}>
                <span className="method" data-method={it.method} translate="no">{it.method}</span>
                <span className="web-name"><b><Words text={it.title} /></b><span className="address" translate="no">{it.address}</span></span>
                <span className="marks">{it.deprecated && <span className="flagged">Deprecated</span>}</span>
              </button>
            </div>
          )}
        </Capped>
      </div>
    </div>
  );
}

function Fields({ title, list }: { title: string; list: WebField[] }) {
  if (!list.length) return null;
  return (
    <section aria-label={title}>
      <h2>{title}</h2>
      <dl className="values">
        {list.map((f) => (
          <div key={f.name}>
            <dt><code translate="no">{f.name}</code> <span className="syn-type" translate="no">{f.type}</span></dt>
            <dd>
              {f.summary && <Words text={f.summary} />}
              {f.choices?.length ? <span className="muted"> One of: <span translate="no">{f.choices.join(", ")}</span></span> : null}
              {!f.required && <span className="muted"> Optional.</span>}
            </dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

/** One address: what it does, who can use it, an example and what it takes. */
export function WebPage({ id }: { id: string }) {
  const { patch, go, open } = useUI();
  const read = useData("web.entry", { id });
  const a = read.data;
  if (a === undefined) return <Waiting of={read} rows={9} />;
  if (a === null)
    return (
      <div className="empty" data-ui="web-gone">
        <h1>Not here any more</h1>
        <p>An update took this address away.</p>
        <Button className="button primary" data-ui="web-back" onClick={() => go({ page: "library", web: "" })}>Open the web API</Button>
      </div>
    );
  return <Shown a={a} patch={patch} openRef={open} />;
}

function Shown({ a, patch, openRef }: { a: WebAction; patch: (r: { code: CodeName }) => void; openRef: (r: Ref) => void }) {
  const { route, copy } = useUI();
  const codes = codesFor(a);
  const chosen = codes.includes(route.code as CodeName) ? (route.code as CodeName) : codes[0];
  const engine = a.engine?.match(/^(\w+)[.:](\w+)/);
  return (
    <article className="web-page" data-ui="web-page" data-name={`${a.method} ${a.address}`}>
      <header className="entry-head"><h1><Words text={a.title} /></h1><span className="muted">Web API</span></header>
      {a.deprecated && <p className="flag"><Icon name="alert" /><span>Deprecated. Do not use it in new work.{a.instead && <> <Words text={a.instead} /></>}</span></p>}
      {a.about && a.about !== a.title && <p className="lead"><Words text={a.about} /></p>}
      <div className="web-address">
        <code translate="no"><span className="method" data-method={a.method}>{a.method}</span> {a.address.split(/(\{[^}]+\})/).map((part, i) => (part.startsWith("{") ? <b key={i}>{part}</b> : part))}</code>
        <button type="button" className="button quiet" data-ui="web-copy" onClick={() => copy(`https://${a.address}`, "Address copied")}><Icon name="copy" />Copy</button>
      </div>
      <dl className="values web-facts">
        <div><dt>From a game</dt><dd>{FROM_GAME[a.who]}</dd></div>
        {a.scopes.length > 0 && <div><dt>The key needs</dt><dd><code translate="no">{a.scopes.join(", ")}</code></dd></div>}
        {a.limit && <div><dt>Limit</dt><dd><Words text={a.limit} /></dd></div>}
        {a.stage && <div><dt>State</dt><dd>{STAGE[a.stage] ?? a.stage}</dd></div>}
        {a.engine && <div><dt>In the engine</dt><dd>{engine ? <button type="button" className="link" data-ui="doc-link" translate="no" onClick={() => openRef({ kind: "class", name: engine[1], member: engine[2] })}>{a.engine}</button> : <code translate="no">{a.engine}</code>}</dd></div>}
        {a.newer && <div><dt>Newer way</dt><dd><code translate="no">{a.newer}</code></dd></div>}
      </dl>
      {a.who === "login" && <p className="flag"><Icon name="alert" /><span>Works only with the login of an account. Never put your login cookie in a script or give it to anyone. Whoever has it has your account.</span></p>}
      {a.who === "open" && <p className="muted">It needs no key and no login.</p>}
      {chosen && (
        <section className="samples" aria-label="Examples">
          <Segments label="Language" id="code" value={chosen} options={codes.map((c) => [c, CODES[c][0]] as const)} pick={(code) => patch({ code })} />
          <Code text={CODES[chosen][1](a)} title="Example" language={chosen} />
        </section>
      )}
      <Fields title="In the address" list={[...a.path, ...a.query]} />
      <Fields title="What you send" list={a.body} />
    </article>
  );
}
