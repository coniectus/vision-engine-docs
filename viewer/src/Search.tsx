import { useEffect } from "react";
import { say } from "./language/interface";
import { locale } from "./language/locale";
import { useEnglish } from "./language/translator";
import { Words } from "./language/Words";
import type { Hit, Kind, Member, Ref, WebItem } from "./api";
import { asRef, brief, idOf, KINDS, stamp, symbolOf, title } from "./logic";
import { KIND_WORD } from "./Entry";
import { kinds } from "./api";
import { asksForWeb, findWeb } from "./webcode";
import { Icon, KindIcon, useData, useUI, Waiting, type Glyph } from "./ui";

export interface Command {
  id: string;
  label: string;
  icon?: Glyph;
  kind?: Kind;
  keys?: string;
  act: () => void;
}
export interface Option {
  key: string;
  ui: string;
  group: string;
  ref?: Ref;
  hit?: Hit;
  command?: Command;
  web?: WebItem;
  note?: string;
}

const LIMIT = 60;
/** With so few results there is room for addresses of the web API below them. */
const FEW = 12;

type Answer = { total: number; hits: Hit[] };
/** Names that were typed come first, then what the English words found. */
function merged(own: Answer, other: Answer): Answer {
  const seen = new Set<string>();
  const hits = [...own.hits.filter((h) => h.matched === "name"), ...other.hits, ...own.hits].filter((h) => {
    const key = `${h.kind}:${h.owner}:${h.name}:${h.signature}`;
    return !seen.has(key) && !!seen.add(key);
  });
  return { hits: hits.slice(0, LIMIT), total: Math.max(own.total, other.total, hits.length) };
}

/** Everything the search field can choose from right now: results, saved entries or commands. */
export function useOptions(query: string, commands: Command[]) {
  const { settings, status, go } = useUI();
  const q = query.trim();
  const commanding = query.startsWith(">");
  const searching = !commanding && q.length > 0;
  const own = useData("search", { q, hidden: settings.showHidden, limit: LIMIT }, { enabled: searching, delay: 40, keep: true });
  // The documentation is English, so other words are looked up in English too.
  const { english, asking } = useEnglish(searching ? q : "");
  const other = useData("search", { q: english, hidden: settings.showHidden, limit: LIMIT }, { enabled: searching && !!english, keep: true });
  const read = english && other.data ? { ...own, data: own.data && merged(own.data, other.data), loading: own.loading || other.loading } : { ...own, loading: own.loading || (!own.data?.hits.length && (asking || other.loading)) };
  const asked = searching && (asksForWeb(q) || asksForWeb(english ?? ""));
  const few = searching && q.length > 3 && !read.loading && (read.data?.hits.length ?? 99) <= FEW;
  const web = useData("web.list", {}, { enabled: asked || few, keep: true });
  const options: Option[] = [];
  const addresses = (limit: number) => {
    for (const it of findWeb(web.data?.items ?? [], english || q, limit)) options.push({ key: `w${it.id}`, ui: "web-result", group: "Web API", web: it, command: { id: it.id, label: it.title, act: () => go({ page: "library", web: it.id }) } });
  };
  const offer = (list: Command[], group: string) => list.forEach((command) => options.push({ key: command.id, ui: "command", group, command }));

  if (commanding) {
    const needle = q.slice(1).trim().toLowerCase();
    offer(commands.filter((c) => needle.split(/\s+/).every((w) => `${c.label} ${say(c.label)}`.toLowerCase().includes(w))), "Commands");
  } else if (searching) {
    if (asked) {
      addresses(5);
      options.push({ key: "web", ui: "web-all", group: "Web API", command: { id: "web", label: "All addresses of the web API", icon: "library", act: () => go({ page: "library", web: "" }) } });
    }
    for (const hit of read.data?.hits ?? []) options.push({ key: `${hit.kind}:${hit.owner}:${hit.name}:${hit.signature}`, ui: "result", group: "", ref: asRef(hit), hit });
    if (few && !asked) addresses(4);
    if (q.length >= 3 && !read.loading) offer(commands.filter((c) => `${c.label} ${say(c.label)}`.toLowerCase().split(" ").some((w) => w.startsWith(q.toLowerCase()))).slice(0, 3), "Commands");
  } else {
    for (const ref of settings.pinned) options.push({ key: `p${idOf(ref)}`, ui: "pinned", group: "Pinned", ref });
    for (const ref of settings.recent) if (!settings.pinned.some((p) => idOf(p) === idOf(ref))) options.push({ key: `r${idOf(ref)}`, ui: "recent", group: "Recent", ref });
    if (!options.length) {
      const counts = { class: "classes", enum: "enums", datatype: "datatypes", library: "libraries", global: "globals", guide: "guides" } as const;
      for (const kind of KINDS) {
        const count = status.counts[counts[kind]];
        if (count) options.push({ key: kind, ui: `browse-${kind}`, group: "", note: count.toLocaleString(locale.now), command: { id: kind, label: kinds[kind], kind, act: () => go({ page: "library", kind }) } });
      }
    }
  }
  return { options, read, searching, commanding, q };
}

/** The dump writes a method as `(a: X) -> Y`, an event as `(a: X)` and a property as its type. */
function kindOf(hit: Hit): Member["kind"] | Hit["kind"] {
  if (hit.kind !== "member" || !hit.signature) return hit.kind;
  if (!hit.signature.startsWith("(")) return "property";
  return hit.signature.includes(") ->") ? "method" : "event";
}

function Found({ text, q, className }: { text: string; q: string; className?: string }) {
  const word = q.split(/[.:\s]+/).filter(Boolean).at(-1) ?? "";
  const at = word ? text.toLowerCase().indexOf(word.toLowerCase()) : -1;
  return at < 0 ? <b className={className}>{text}</b> : <b className={className}>{text.slice(0, at)}<mark>{text.slice(at, at + word.length)}</mark>{text.slice(at + word.length)}</b>;
}

export function SearchPage({ list, choose, line }: { list: ReturnType<typeof useOptions>; choose: (o: Option) => void; line: string }) {
  const { route, status, go } = useUI();
  const { options, read, searching, q } = list;
  const active = Math.min(route.at ?? (searching ? 0 : -1), options.length - 1);
  useEffect(() => {
    if (route.at !== undefined) document.getElementById(`option-${active}`)?.scrollIntoView({ block: "nearest" });
  }, [active, route.at]);
  const groups = [...new Set(options.map((o) => o.group))];
  const total = read.data?.total ?? 0;
  return (
    <div className="search-page">
      {searching ? (
        <h1 className="hidden-title">Results for {q}</h1>
      ) : (
        <h1 className="state" data-ui="state" data-tip={status.updatedAt ? `Updated ${stamp(status.updatedAt)}` : undefined}>
          {brief(status)}
          {line && <span>{line}</span>}
        </h1>
      )}
      {searching && !read.data && <Waiting of={read} />}
      {searching && read.data && !read.data.hits.length && !read.loading && !options.some((o) => o.web) && (
        <div className="empty" data-ui="no-results">
          <p>Nothing is called “{q}”.</p>
          <Suggest q={q} />
        </div>
      )}
      <div id="options" role="listbox" aria-label={searching ? "Results" : "Pinned and recent"} aria-busy={searching && read.loading} data-stale={searching && read.loading ? "" : undefined}>
        {groups.map((group) => (
          <div key={group} role="group" aria-label={group || undefined} className="rows">
            {group && <h2 aria-hidden="true">{group}</h2>}
            {options.map((o, i) => o.group === group && (
              <button type="button" role="option" tabIndex={-1} className={o.web ? "row web" : "row"} id={`option-${i}`} key={o.key} data-ui={o.ui} data-name={o.ref ? title(o.ref) : o.command?.id} data-kind={o.hit?.kind ?? o.ref?.kind} data-ref={o.ref ? JSON.stringify(o.ref) : undefined} aria-selected={i === active} onClick={() => choose(o)}>
                <Row option={o} q={q} />
              </button>
            ))}
          </div>
        ))}
      </div>
      {searching && !read.loading && total > options.length && <p className="muted more-results">The best {LIMIT} of {total.toLocaleString(locale.now)}. Another word narrows it down.</p>}
      {!searching && !options.length && <p className="empty"><button className="button" data-ui="go-library" onClick={() => go({ page: "library" })}>Open the library</button></p>}
    </div>
  );
}

function Row({ option: { ref, hit, command, note, web }, q }: { option: Option; q: string }) {
  if (web)
    return (
      <>
        <span className="method" data-method={web.method} translate="no">{web.method}</span>
        <span className="web-name"><b><Words text={web.title} /></b><span className="address" translate="no">{web.address}</span></span>
        <span className="marks">{web.deprecated && <span className="flagged">Deprecated</span>}</span>
      </>
    );
  if (command)
    return (
      <>
        {command.kind ? <KindIcon kind={command.kind} /> : <Icon name={command.icon!} />}
        <span className="name"><b className="words">{command.label}</b>{note && <span className="count">{note}</span>}</span>
        <span className="about" />
        <span className="marks">{command.keys && <kbd>{command.keys}</kbd>}</span>
      </>
    );
  const { name, member, kind } = ref!;
  const words = kind === "guide" ? "words" : undefined;
  const shown = hit ? kindOf(hit) : member ? (kind === "enum" ? "enumItem" : "member") : kind;
  return (
    <>
      <KindIcon kind={shown} name={member ?? name} />
      <span className="name" translate="no">
        {member && <span className="owner">{kind === "global" ? "" : `${name}.`}</span>}
        {hit ? <Found text={member ?? name} q={q} className={words} /> : <b className={words}>{words ? <Words text={name} /> : member ?? name}</b>}
        {hit?.signature && shown === "property" && <span className="syn-type"> {hit.signature}</span>}
        {hit?.kind === "enumItem" && <span className="syn-number"> {hit.signature}</span>}
        {hit && (shown === "method" || shown === "event") && <span className="syn-operator">()</span>}
      </span>
      <span className="about">{hit ? <Words text={hit.summary} first /> : ""}</span>
      <span className="marks">{hit?.deprecated && <span className="flagged">Deprecated</span>}{!hit && (member ? symbolOf(ref!).startsWith("Enum") ? "Enum item" : "Member" : KIND_WORD[kind])}</span>
    </>
  );
}

/** A name that finds nothing is often one word too many or a letter off at the end. */
function Suggest({ q }: { q: string }) {
  const { go, open, settings, save } = useUI();
  const words = q.split(/[\s.:]+/).filter(Boolean);
  const shorter = words.length > 1 ? words.at(-1)! : q.length > 4 ? q.slice(0, Math.ceil(q.length * 0.6)) : "";
  const read = useData("search", { q: shorter, hidden: settings.showHidden, limit: 4 }, { enabled: !!shorter });
  const hits = read.data?.hits ?? [];
  return (
    <>
      {hits.length > 0 && (
        <p>
          Did you mean{" "}
          {hits.map((h, i) => {
            const ref = asRef(h);
            return <span key={i}>{i > 0 && (i === hits.length - 1 ? " or " : ", ")}<button type="button" className="link" data-ui="suggestion" data-name={title(ref)} onClick={() => open(ref)}>{title(ref)}</button></span>;
          })}?
        </p>
      )}
      <div className="actions">
        <button type="button" className="button" data-ui="go-library" onClick={() => go({ page: "library" })}>Browse the library</button>
        {!settings.showHidden && <button type="button" className="button quiet" data-ui="show-hidden" onClick={() => save({ showHidden: true })}>Look in deprecated and internal too</button>}
      </div>
    </>
  );
}
