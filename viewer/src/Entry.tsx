import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { host, message, type Entry, type Kind, type Member, type Ref, type Sample } from "./api";
import { amount, groupMembers, idOf, lockOf, sentence, snippet, symbolOf, title, type Group } from "./logic";
import { plain } from "./markdown";
import { counted, mediaIn } from "./media";
import { MediaItem, MediaLine, OnceProvider } from "./Stage";
import { Inline, Prose } from "./Prose";
import { Words } from "./language/Words";
import { Translated } from "./language/LanguageSettings";
import { Capped, Code, Fold, Icon, IconButton, KindIcon, LookIcon, Segments, Syntax, toggled, useData, useUI, Waiting, walk } from "./ui";

export const KIND_WORD: Record<Kind, string> = { class: "Class", enum: "Enum", datatype: "Data type", library: "Library", global: "Global", guide: "Guide" };

/** Search names the owner of a member, not its kind. An owner that is no class is one of these. */
const OWNERS: Kind[] = ["class", "datatype", "library", "global"];

export function EntryPage() {
  const { route, patch, go, settings, save } = useUI();
  const ref = route.ref!;
  const [turn, setTurn] = useState(0);
  const tries = ref.kind === "class" ? OWNERS : [ref.kind];
  const read = useData("entry", { kind: tries[turn] ?? ref.kind, name: ref.name });
  const entry = read.data;
  const more = entry === null && turn + 1 < tries.length;
  useEffect(() => {
    if (more) setTurn((n) => n + 1);
    else if (entry && entry.kind !== ref.kind) {
      patch({ ref: { ...ref, kind: entry.kind } });
      save({ recent: settings.recent.map((r) => (idOf(r) === idOf(ref) ? { ...r, kind: entry.kind } : r)) });
      setTurn(0);
    }
  }, [entry, more]);

  if (entry === undefined || more) return <Waiting of={{ ...read, data: undefined }} rows={9} />;
  if (entry === null)
    return (
      <div className="empty" data-ui="entry-missing">
        <h1>{ref.name}</h1>
        <p>This entry is not in the current documentation. It may have been removed or renamed.</p>
        <button className="button" data-ui="search-name" onClick={() => go({ page: "search", q: ref.name })}>Search for {ref.name}</button>
      </div>
    );
  return <Loaded entry={entry} />;
}

function Loaded({ entry }: { entry: Entry }) {
  const { route, patch, go, open, copy, togglePin, isPinned, toast } = useUI();
  const self: Ref = { kind: entry.kind, name: entry.name };
  const guide = entry.kind === "guide";
  const first = sentence(entry.summary || (guide ? "" : entry.description));
  const [once, setOnce] = useState(false);
  const here = useMemo(() => ({ once, showHere: () => setOnce(true) }), [once]);
  const has = (text: string) => mediaIn([text]);
  const rest = !guide && (plain(entry.description) !== first || (has(entry.description).length > 0 && !has(entry.summary).length)) ? entry.description : plain(entry.summary) !== first ? entry.summary : "";
  const own = entry.samples.length ? entry.samples : entry.members.find((m) => m.samples.length && (m.from === entry.name || !m.from))?.samples ?? [];
  const pinned = isPinned(self);
  const inRest = counted(has(rest));
  const texts = [guide ? (entry.body ?? entry.description) : entry.description, ...(entry.items ?? []).map((it) => it.summary)];
  const openRest = () => {
    if (inRest && !route.open?.includes("about")) patch({ open: [...(route.open ?? []), "about"] });
  };
  return (
    <OnceProvider value={here}>
    <article data-ui="entry" data-name={entry.name} data-ref={JSON.stringify(self)}>
      <header className="entry-head">
        <KindIcon kind={entry.kind} name={entry.name} />
        <h1 translate="no">{guide ? <Words text={entry.name} /> : entry.name}</h1>
        <span className="muted">{KIND_WORD[entry.kind]}</span>
        <div className="tools">
          {entry.kind === "class" && (
            <Segments label="View" id="view" value={route.map ? "map" : "reference"} options={[["reference", "Members"], ["map", "Map"]]} pick={(v) => patch({ map: v === "map" })} />
          )}
          <IconButton id="pin" icon="pin" label={pinned ? "Unpin" : "Pin"} on={pinned} act={() => togglePin(self)} />
          <IconButton id="copy-symbol" icon="copy" label={`Copy ${guide ? "title" : symbolOf(self)}`} act={() => copy(guide ? entry.name : symbolOf(self))} />
          {!guide && <IconButton id="export-entry" icon="export" label="Export this" act={() => go({ page: "export", roots: [self] })} />}
          <IconButton id="open-source" icon="link" label="Open on create.roblox.com" act={() => host.link(entry.url).catch((e) => toast({ text: message(e), tone: "bad" }))} />
        </div>
      </header>
      {entry.deprecated && <Deprecated text={entry.deprecated} />}
      {!route.map && <Translated />}
      {route.map ? (
        <MapView entry={entry} />
      ) : (
        <>
          <MediaLine texts={texts} then={openRest} />
          {first && <p className="lead" translate="no"><Inline text={sentenceSource(entry.summary, first) || first} base={entry.url} /></p>}
          {rest && <Fold name="about" label={<>More about it{inRest && <span className="muted">{inRest}</span>}</>}><Prose text={rest} base={entry.url} /></Fold>}
          {!!entry.mostUsed?.length && (
            <p className="most-used" data-ui="most-used">
              <span className="muted">Most used</span>
              {entry.mostUsed.map((m) => <button type="button" className="link" key={m} data-ui="doc-link" data-ref={JSON.stringify({ kind: "class", name: entry.name, member: m })} translate="no" onClick={() => open({ kind: "class", name: entry.name, member: m })}>{m}</button>)}
            </p>
          )}
          <Samples list={own} name="entry" />
          {!guide && !own.length && <Borrowed name={entry.name} />}
          {entry.interactive && <p className="muted" data-ui="interactive">This page is interactive. <button type="button" className="link web" data-ui="web-link" onClick={() => host.link(entry.url).catch((e) => toast({ text: message(e), tone: "bad" }))}>Open it on create.roblox.com</button>.</p>}
          {guide && <Prose text={entry.body ?? entry.description} base={entry.url} />}
          {!guide && <Members entry={entry} />}
        </>
      )}
    </article>
    </OnceProvider>
  );
}

/** Keeps the links of a summary that is one sentence. */
const sentenceSource = (summary: string, first: string) => (plain(summary) === first ? summary : "");

function Deprecated({ text }: { text: string }) {
  const plainWord = /^deprecated\.?$/i.test(text.trim());
  return (
    <p className="flag">
      <Icon name="alert" />
      <span>{plainWord ? "Deprecated. Do not use it in new work." : <span translate="no"><Inline text={text} /></span>}</span>
    </p>
  );
}

function Samples({ list, name }: { list: Sample[]; name: string }) {
  if (!list.length) return null;
  const draw = (s: Sample, i: number) => {
    const says = s.description && <p className="muted small" translate="no"><Inline text={sentence(s.description)} /></p>;
    // "The script below" has to stand above it.
    const above = /\b(below|following)\b/i.test(sentence(s.description));
    return (
      <div key={i}>
        {above && says}
        <Code text={s.code} title={s.title || "Example"} language={s.language} />
        {!above && says}
      </div>
    );
  };
  return (
    <section className="samples" aria-label="Examples">
      {draw(list[0], 0)}
      {list.length > 1 && <Fold name={`samples:${name}`} ui="more-examples" label={amount(list.length - 1, "more example")}>{list.slice(1).map(draw)}</Fold>}
    </section>
  );
}

/** A page without an example shows one of another page that uses it, and says whose it is. */
function Borrowed({ name, member }: { name: string; member?: string }) {
  const { open } = useUI();
  const found = useData("example", { name, member }).data;
  if (!found) return null;
  return (
    <section className="samples" aria-label="Examples" data-ui="borrowed">
      <div>
        <Code text={found.code} title={found.title || "Example"} language={found.language} />
        <p className="muted small">Example from <button type="button" className="link" data-ui="doc-link" onClick={() => open(found.from)}><Words text={title(found.from)} /></button></p>
      </div>
    </section>
  );
}

/* ---------- Members ---------- */

function Members({ entry }: { entry: Entry }) {
  const { route, patch, settings, save } = useUI();
  const wanted = route.ref?.member;
  const filter = route.filter ?? "";
  const placed = useRef(route.open !== undefined);
  const isEnum = entry.kind === "enum";
  const groups = groupMembers(entry, filter, settings.showHidden, wanted);
  const needle = filter.trim().toLowerCase();
  const items = (entry.items ?? []).filter((it) => (settings.showHidden || !it.deprecated || it.name === wanted) && it.name.toLowerCase().includes(needle));

  useLayoutEffect(() => {
    if (placed.current || !wanted) return;
    placed.current = true;
    const group = groups.find((g) => g.members.some((m) => m.name === wanted));
    patch({ open: [`group:${group?.name}`, `m:${wanted}#0`, ...(isEnum ? ["all:items"] : [])] });
    requestAnimationFrame(() => {
      const row = document.querySelector<HTMLElement>(`[data-ui="member"][data-name="${CSS.escape(wanted)}"]`);
      row?.focus({ preventScroll: true });
      row?.scrollIntoView({ block: "center" });
    });
  }, []);

  if (!entry.members.length && !entry.items?.length) return entry.summary || entry.description ? null : <p className="empty" data-ui="undescribed">Roblox lists this {KIND_WORD[entry.kind].toLowerCase()} but has not described it yet.{isEnum && " Its items are not known."}</p>;
  const missing = wanted && !filter && !groups.some((g) => g.members.some((m) => m.name === wanted)) && !items.some((it) => it.name === wanted);
  const count = isEnum ? entry.items!.length : entry.members.length;
  return (
    <section className="members" aria-label={isEnum ? "Items" : "Members"} onKeyDown={(e) => walk(e, '[data-ui="member"],[data-ui="ancestor"]')}>
      <div className="section-head">
        <h2>{isEnum ? "Items" : "Members"}</h2>
        {count > 8 && (
          <div className="field">
            <Icon name="search" />
            <input data-ui="member-filter" aria-label={isEnum ? "Filter items" : "Filter members"} placeholder="Filter" spellCheck={false} value={filter} onChange={(e) => patch({ filter: e.target.value })} />
          </div>
        )}
      </div>
      {missing && <p className="muted">{wanted} is no longer part of {entry.name}.</p>}
      {items.length > 0 && <Items entry={entry} items={items} />}
      {groups.map((g) => <MemberGroup key={g.name} group={g} entry={entry} searching={!!needle} />)}
      {!groups.length && !items.length && (
        <p className="empty" data-ui="no-members">
          {needle ? <>Nothing here is called “{filter.trim()}”.</> : "Everything here is deprecated or internal."}{" "}
          {!settings.showHidden && <button className="link" data-ui="show-hidden" onClick={() => save({ showHidden: true })}>Show deprecated and internal</button>}
        </p>
      )}
    </section>
  );
}

function Items({ entry, items }: { entry: Entry; items: NonNullable<Entry["items"]> }) {
  const { copy } = useUI();
  return (
    <div className="rows">
      <Capped name="items" items={items} limit={100}>
        {(it) => {
          const name = `Enum.${entry.name}.${it.name}`;
          const shows = mediaIn([it.summary]);
          return (
            <div key={it.name}>
            <button type="button" className="row member" data-ui="member" data-name={it.name} data-ref={JSON.stringify({ kind: "enum", name: entry.name, member: it.name })} aria-label={`Copy ${name}`} onClick={() => copy(name)}>
              <KindIcon kind="enumItem" />
              <span className="name"><b translate="no">{it.name}</b> <span className="syn-number">{it.value}</span></span>
              <span className="about"><Words text={it.summary} first /></span>
              <span className="marks">{it.deprecated && <span className="flagged">Deprecated</span>}<Icon name="copy" className="faint" /></span>
            </button>
            {shows.length > 0 && <div className="item-media">{shows.map((m) => <MediaItem key={m.address} media={m} />)}</div>}
            </div>
          );
        }}
      </Capped>
    </div>
  );
}

function MemberGroup({ group, entry, searching }: { group: Group; entry: Entry; searching: boolean }) {
  const { route, patch } = useUI();
  const key = `group:${group.name}`;
  const open = !group.inherited || searching || !!route.open?.includes(key);
  const seen = new Map<string, number>();
  return (
    <div className="group">
      {group.inherited && (
        <button type="button" className="row ancestor" data-ui="ancestor" data-name={group.name} aria-expanded={open} onClick={() => patch({ open: toggled(route.open, key) })}>
          <Icon name={open ? "down" : "chevron"} />
          <span className="name">From <b translate="no">{group.name}</b></span>
          <span className="about" translate="no">{!open && group.members.slice(0, 5).map((m) => m.name).join(", ")}</span>
          <span className="marks">{group.members.length}</span>
        </button>
      )}
      {open && (
        <div className="rows">
          {group.members.map((m) => {
            const n = seen.get(m.name) ?? 0;
            seen.set(m.name, n + 1);
            return <MemberRow key={`${m.name}#${n}`} id={`m:${m.name}#${n}`} m={m} entry={entry} />;
          })}
        </div>
      )}
    </div>
  );
}

function MemberRow({ m, entry, id }: { m: Member; entry: Entry; id: string }) {
  const { route, patch } = useUI();
  const open = !!route.open?.includes(id);
  const lock = lockOf(m);
  const call = m.kind !== "property" && m.kind !== "constant" && m.kind !== "event";
  const type = m.kind === "property" || m.kind === "constant" ? m.type : call ? m.returns.map((r) => r.type).filter((t) => t !== "()").join(", ") : "";
  return (
    <div className={open ? "opened" : undefined}>
      <button type="button" className="row member" data-ui="member" data-name={m.name} data-kind={m.kind} data-ref={JSON.stringify({ kind: entry.kind, name: entry.name, member: m.name })} aria-expanded={open} onClick={() => patch({ open: toggled(route.open, id) })}>
        <KindIcon kind={m.kind} />
        <span className="name">
          <b translate="no" className={m.deprecated ? "struck" : undefined}>{m.name}</b>
          {(call || m.kind === "event") && <span className="syn-operator" translate="no">(<wbr />{m.params.map((p) => p.name).join(", ")})</span>}
          {type && <span className="syn-type" translate="no"> {type}</span>}
        </span>
        <span className="about"><Words text={m.summary} first /></span>
        <span className="marks">
          {m.yields && <Mark icon="wait" label="Waits for an answer" />}
          {m.deprecated && <span className="flagged">Deprecated</span>}
          {lock && <Mark icon={lock.icon} label={lock.label} />}
        </span>
      </button>
      {open && <MemberDetail m={m} entry={entry} />}
    </div>
  );
}

const Mark = ({ icon, label }: { icon: string; label: string }) => (
  <span className="mark" role="img" aria-label={label} data-tip={label}><LookIcon look={`${icon} plain`} /></span>
);

function MemberDetail({ m, entry }: { m: Member; entry: Entry }) {
  const { copy, open } = useUI();
  const symbol = symbolOf({ kind: entry.kind, name: entry.name, member: m.name });
  const code = snippet(entry, m);
  const lock = lockOf(m);
  const shown = sentence(m.summary);
  const isCall = m.signature.startsWith("(");
  const facts = [
    lock?.label,
    m.yields && "Waits for an answer before the script goes on",
    m.default != null && m.default !== "" && <>Starts as <Syntax text={m.default} /></>,
    m.threadSafety === "Safe" && "Safe in parallel scripts",
    m.threadSafety === "ReadSafe" && "Safe to read in parallel scripts",
    m.from && m.from !== entry.name && <>Comes from <button type="button" className="link" data-ui="doc-link" onClick={() => open({ kind: entry.kind, name: m.from, member: m.name })}>{m.from}</button></>,
  ].filter(Boolean) as ReactNode[];
  return (
    <div className="detail" data-inspect-name={symbol} data-ui="member-detail">
      {isCall && <pre className="signature" tabIndex={0} aria-label="Signature"><Syntax text={m.name + m.signature} /></pre>}
      <div className="actions">
        <button type="button" className="button" data-ui="copy-member" onClick={() => copy(symbol)}><Icon name="copy" />Copy name</button>
        <button type="button" className="button" data-ui="copy-code" data-tip={code.length < 90 && !code.includes("\n") ? code : undefined} onClick={() => copy(code, "Code copied")}><Icon name="code" />Copy as code</button>
      </div>
      {m.deprecated && <Deprecated text={m.deprecated} />}
      <MediaLine texts={[m.description || m.summary, ...m.params.map((p) => p.summary), ...m.returns.map((r) => r.summary)]} />
      <Samples list={m.samples} name={m.name} />
      {!m.samples.length && <Borrowed name={m.from || entry.name} member={m.name} />}
      {((plain(m.description) || plain(m.summary)) !== shown || mediaIn([m.description || m.summary]).length > 0) && <Prose text={m.description || m.summary} base={entry.url} />}
      {(m.params.some((p) => p.summary) || m.returns.some((r) => r.summary)) && (
        <dl className="values">
          {m.params.map((p, i) => <div key={i}><dt><Syntax text={`${p.name}: ${p.type}${p.default ? ` = ${p.default}` : ""}`} /></dt><dd><Prose text={p.summary} base={entry.url} /></dd></div>)}
          {m.returns.map((r, i) => <div key={`r${i}`}><dt>Returns <Syntax text={r.type} /></dt><dd><Prose text={r.summary} base={entry.url} /></dd></div>)}
        </dl>
      )}
      {facts.length > 0 && <ul className="facts">{facts.map((f, i) => <li key={i}>{f}</li>)}</ul>}
    </div>
  );
}

/* ---------- Map ---------- */

/** Old spellings such as `shape` beside `Shape` are the same member. */
function through(via: string[]): string {
  const names = via.filter((v, i) => via.findIndex((x) => x.toLowerCase() === v.toLowerCase()) === i);
  return names.slice(0, 6).join(", ") + (names.length > 6 ? ` and ${names.length - 6} more` : "");
}

function MapView({ entry }: { entry: Entry }) {
  const { open } = useUI();
  const read = useData("map", { name: entry.name });
  const map = read.data;
  const box = useRef<HTMLDivElement>(null);
  // Coming from another map, the arrow keys go on from the entry in the middle.
  useEffect(() => {
    if (map && document.activeElement?.tagName === "MAIN") box.current?.querySelector<HTMLElement>("[aria-current]")?.focus({ preventScroll: true });
  }, [map]);
  if (!map) return <Waiting of={read} />;
  const chain = [...map.chain.filter((n) => n !== entry.name)].reverse();
  const node = (name: string, depth: number, here = false, note?: string) => (
    <button type="button" className="node" key={name} style={{ "--depth": depth } as React.CSSProperties} data-ui="map-link" data-name={name} data-ref={JSON.stringify({ kind: "class", name })} aria-current={here ? "true" : undefined} onClick={() => (here ? undefined : open({ kind: "class", name }, { map: true }))}>
      <KindIcon kind="class" name={name} /><b translate="no">{name}</b>{note && <span className="muted">{note}</span>}
    </button>
  );
  const links = (["usedBy", "uses"] as const).map((direction) => ({ direction, list: map.links.filter((l) => l.direction === direction && l.to !== entry.name) }));
  return (
    <div className="map" ref={box} onKeyDown={(e) => walk(e, '[data-ui="map-link"]')}>
      <section aria-label="Family">
        <h2>Family</h2>
        <div className="tree">
          {chain.map((name, i) => node(name, i))}
          {node(entry.name, chain.length, true)}
          <Capped name="children" items={map.children} limit={40}>{(c) => node(c.name, chain.length + 1, false, c.count ? amount(c.count, "member") : undefined)}</Capped>
        </div>
      </section>
      {links.map(({ direction, list }) => list.length > 0 && (
        <section key={direction} aria-label={direction === "uses" ? "Uses" : "Used by"}>
          <h2>{direction === "uses" ? "Uses" : "Used by"}</h2>
          <div className="rows">
            <Capped name={direction} items={list} limit={30}>
              {(l) => (
                <button type="button" className="row" key={l.kind + l.to} data-ui="map-link" data-name={l.to} data-ref={JSON.stringify({ kind: l.kind, name: l.to })} onClick={() => open({ kind: l.kind, name: l.to })}>
                  <KindIcon kind={l.kind} name={l.to} />
                  <span className="name"><b translate="no">{l.to}</b></span>
                  <span className="about">{through(l.via)}</span>
                </button>
              )}
            </Capped>
          </div>
        </section>
      ))}
    </div>
  );
}
