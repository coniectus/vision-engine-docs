import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { host, message, type Change, type Delta, type Ref } from "./api";
import { locale } from "./language/locale";
import { amount, groupChanged, groupChanges, groupReleases, splitChanges, title, type ApiChanges } from "./logic";
import type { Look } from "./icons/pick";
import { Inline } from "./Prose";
import { Translated } from "./language/LanguageSettings";
import { Button, Capped, Fold, Icon, IconButton, KindIcon, LookIcon, Syntax, useData, useUI, Waiting, walk } from "./ui";

export function NewsPage() {
  const { route, patch, store } = useUI();
  const read = useData("releases", {});
  const items = read.data?.items ?? [];
  const filter = (route.filter ?? "").trim();
  const at = Math.max(0, items.findIndex((r) => r.release === route.release));
  const current = items[at];
  const pick = (release: number | undefined) => release && patch({ release, filter: undefined, open: [] });
  if (!read.data) return <><h1>What's new</h1><Waiting of={read} rows={9} /></>;
  if (!current)
    return (
      <div className="empty" data-ui="news-empty">
        <h1>What's new</h1>
        <p>Release notes come with an update.</p>
        <Button className="button primary" data-ui="news-update" disabled={store.job.busy} onClick={() => void store.run(true)}>Update now</Button>
      </div>
    );
  return (
    <div className="news">
      <div className="page-head">
        <h1>Release {current.release}</h1>
        <span className="muted">{dateOf(current.date)}</span>
        <div className="tools">
          <IconButton id="release-older" icon="back" label="Older release" disabled={at + 1 >= items.length} act={() => pick(items[at + 1]?.release)} />
          <IconButton id="release-newer" icon="forward" label="Newer release" disabled={at === 0} act={() => pick(items[at - 1]?.release)} />
        </div>
      </div>
      <Translated />
      <div className="split">
        <Releases items={items} current={current.release} filter={filter} pick={pick} />
        <Release release={current.release} />
      </div>
    </div>
  );
}

/** Hundreds of releases stand in groups of a hundred, and only one group is open. It is the one of the shown release at first. */
function Releases({ items, current, filter, pick }: { items: { release: number }[]; current: number; filter: string; pick: (release: number) => void }) {
  const { route, patch } = useUI();
  const field = useRef<HTMLInputElement>(null);
  const place = useRef<HTMLElement>(null);
  const [narrow, setNarrow] = useState(false);
  // Beside the notes the group of the shown release is open. Above them it would push them down.
  useEffect(() => {
    const watch = new ResizeObserver(() => place.current && setNarrow(getComputedStyle(place.current).display === "flex"));
    watch.observe(place.current!.parentElement!);
    return () => watch.disconnect();
  }, []);
  const groups = groupReleases(items.map((it) => it.release));
  const chosen = route.open?.find((it) => it.startsWith("group:"));
  const open = filter ? -1 : chosen ? Number(chosen.slice(6)) : narrow ? -1 : Math.floor(current / 100);
  const show = (group: number) => patch({ filter: undefined, open: [...(route.open ?? []).filter((it) => !it.startsWith("group:")), `group:${group}`] });
  const found = filter ? items.map((it) => it.release).filter((n) => String(n).includes(filter)) : [];
  const grid = (list: number[]) => (
    <div className="release-grid">
      {list.map((n) => (
        <button type="button" key={n} className="choice" data-ui="release" data-name={n} aria-pressed={n === current} onClick={() => { if (filter) field.current?.focus(); pick(n); }}>{n}</button>
      ))}
    </div>
  );
  return (
    <aside ref={place} aria-label="Releases" data-filter={!!filter} onKeyDown={(e) => walkGrid(e, '[data-ui="release"]')}>
      <div className="field">
        <Icon name="search" />
        <input ref={field} data-ui="release-filter" inputMode="numeric" aria-label="Find a release" placeholder="Release" value={route.filter ?? ""} onChange={(e) => patch({ filter: e.target.value })} />
      </div>
      {filter && (found.length ? grid(found) : <p className="muted">None with {filter}</p>)}
      <div className="release-groups">
        {groups.map(({ group, list }) => (
          <div className="fold" key={group}>
            <button type="button" className="fold-button" data-ui="release-group" data-name={group} aria-expanded={group === open} onClick={() => show(group === open ? -1 : group)}>
              <Icon name={group === open ? "down" : "chevron"} />
              <span translate="no">{list.at(-1)}–{list[0]}</span>
            </button>
            {group === open && grid(list)}
          </div>
        ))}
      </div>
    </aside>
  );
}

/** Arrow keys follow what is seen: left and right to the next number, up and down to the next line. */
function walkGrid(e: KeyboardEvent, selector: string) {
  const target = e.target as HTMLElement;
  const sideways = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
  const down = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (!target.matches(selector) || (!sideways && !down) || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return walk(e, selector);
  const all = Array.from(target.parentElement!.querySelectorAll<HTMLElement>(selector));
  const line = all.filter((it) => it.offsetTop === all[0].offsetTop).length;
  const to = all.indexOf(target) + (sideways ?? down! * line);
  e.preventDefault();
  if (to < 0 && down) e.currentTarget.querySelector<HTMLElement>("input")?.focus();
  else all[Math.max(0, Math.min(all.length - 1, to))].focus();
}

function dateOf(date?: string): string {
  const at = date ? new Date(date) : null;
  return at && !Number.isNaN(at.valueOf()) ? at.toLocaleDateString(locale.now, { dateStyle: "long" }) : "";
}

function Release({ release }: { release: number }) {
  const { toast } = useUI();
  const read = useData("release", { release });
  if (!read.data) return <div className="release-body"><Waiting of={read} rows={9} /></div>;
  const { api, notes, url } = read.data;
  const { open, internal } = splitChanges(api ?? { added: [], removed: [], changed: [] });
  const some = open.added.length + open.removed.length + open.changed.length > 0;
  const kinds = [["improvement", "Improvements"], ["fix", "Fixes"]] as const;
  return (
    <div className="release-body" data-ui="release-body" data-name={release}>
      {kinds.map(([kind, label]) => {
        const list = notes.filter((n) => n.kind === kind && !/^\W*(TBD|TODO)\W*$/i.test(n.text)).sort((a, b) => Number(a.status === "pending") - Number(b.status === "pending"));
        return list.length > 0 && (
          <section key={kind} aria-label={label} data-ui={`notes-${kind}`}>
            <h2>{label}</h2>
            <ul className="notes">
              <Capped name={kind} items={list} limit={40}>
                {(n, i) => <li key={i} data-status={n.status}><LookIcon look={n.status === "pending" ? "clock pending" : kind === "fix" ? "fix plain" : "improvement plain"} /><span><span translate="no"><Inline text={n.text} base={url} /></span>{n.status === "pending" && <span className="pending" data-tip="Announced, not switched on yet">Pending</span>}</span></li>}
              </Capped>
            </ul>
          </section>
        );
      })}
      {(some || internal.entries > 0) && (
        <section aria-label="API changes">
          <h2>In the API</h2>
          <Changes api={open} />
          {internal.entries > 0 && (
            <Fold name="internal" ui="internal" label={<>Internal <span className="muted">{internal.entries.toLocaleString()}</span></>}>
              <Changes api={internal} prefix="internal-" />
            </Fold>
          )}
        </section>
      )}
      {!some && !internal.entries && !notes.length && <p className="muted">Nothing was published for this release.</p>}
      <button type="button" className="button quiet" data-ui="open-source" onClick={() => host.link(url).catch((e) => toast({ text: message(e), tone: "bad" }))}><Icon name="link" />Open on create.roblox.com</button>
    </div>
  );
}

function Changes({ api, prefix = "" }: { api: ApiChanges; prefix?: string }) {
  return (
    <>
      <Refs label="Added" mark="added plain" name={`${prefix}added`} list={api.added} />
      <Changed name={`${prefix}changed`} list={api.changed} />
      <Refs label="Removed" mark="removed plain" name={`${prefix}removed`} list={api.removed} gone />
    </>
  );
}

/** An entry that is gone has no page to open, so its name is text. */
function Name({ to, gone, children }: { to: Ref; gone?: boolean; children: string }) {
  const { open } = useUI();
  if (gone) return <span className="gone" translate="no">{children}</span>;
  return <button type="button" translate="no" className="link" data-ui="change" data-name={title(to)} data-ref={JSON.stringify(to)} onClick={() => open(to)}>{children}</button>;
}

function Refs({ label, mark, name, list, gone }: { label: string; mark: Look; name: string; list: Delta[]; gone?: boolean }) {
  if (!list.length) return null;
  return (
    <div className="changes" data-ui={`changes-${name}`}>
      <h3><LookIcon look={mark} />{label}</h3>
      <Capped name={name} items={groupChanges(list)} limit={40}>
        {(g) => (
          <div className="change" key={g.ref.kind + g.ref.name}>
            <KindIcon kind={g.ref.kind} name={g.ref.name} />
            <span className="whole"><Name to={g.ref} gone={gone && g.whole}>{g.ref.name}</Name></span>
            {g.whole ? (
              <span className="of note-of">{g.members.length > 0 && amount(g.members.length, g.ref.kind === "enum" ? "item" : "member")}</span>
            ) : (
              <span className="of names">{g.members.map((m, i) => <Name key={i} to={m} gone={gone}>{m.member!}</Name>)}</span>
            )}
          </div>
        )}
      </Capped>
    </div>
  );
}

function Changed({ name, list }: { name: string; list: Change[] }) {
  if (!list.length) return null;
  return (
    <div className="changes" data-ui={`changes-${name}`}>
      <h3><LookIcon look="function plain" />Changed</h3>
      <Capped name={name} items={groupChanged(list)} limit={40}>
        {(g) => (
          <div className="change" key={g.ref.kind + g.ref.name}>
            <KindIcon kind={g.ref.kind} name={g.ref.name} />
            <span className="whole"><Name to={g.ref}>{g.ref.name}</Name></span>
            <div className="of">
              {g.items.map(({ ref, before, after }, i) => (
                <div className="diff" key={i}>
                  {ref.member && <Name to={ref}>{ref.member}</Name>}
                  {before && !after && <span>no longer <Syntax text={before} /></span>}
                  {before && after && <span className="was"><Syntax text={before} /></span>}
                  {before && after && <Icon name="forward" />}
                  {after && <span>{!before && "now "}{after === "open to scripts" ? after : <Syntax text={after} />}</span>}
                </div>
              ))}
            </div>
          </div>
        )}
      </Capped>
    </div>
  );
}
