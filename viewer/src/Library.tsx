import { kinds, type Kind } from "./api";
import { KINDS } from "./logic";
import { Words } from "./language/Words";
import { EngineMap } from "./EngineMap";
import { ExampleList } from "./Examples";
import { WebList, WebPage } from "./WebApi";
import { Capped, Icon, KindIcon, Segments, useData, useUI, Waiting, walk } from "./ui";

const folderName = (path: string) => {
  const words = path.replace(/[-_]/g, " ");
  return words[0].toUpperCase() + words.slice(1);
};

export function LibraryPage() {
  const { route } = useUI();
  return route.web ? <WebPage id={route.web} /> : <Kinds />;
}

function Kinds() {
  const { route, patch, settings, save, open } = useUI();
  const web = route.web !== undefined;
  const examples = route.examples !== undefined;
  const chart = route.chart !== undefined;
  const kind: Kind = route.kind ?? "class";
  const filter = route.filter ?? "";
  const needle = filter.trim().toLowerCase();
  const read = useData("browse", { kind, hidden: settings.showHidden }, { enabled: !web && !examples && !chart });
  const items = read.data?.items.filter((it) => it.name.toLowerCase().includes(needle)) ?? [];
  const byFolder = kind === "guide" && !needle;
  const groups = byFolder ? [...new Set(items.map((it) => it.group))].sort() : [""];
  return (
    <div className="library" onKeyDown={(e) => walk(e, '[data-ui="library-item"]')}>
      <div className="page-head">
        <h1>Library</h1>
        <Segments<Kind | "web" | "examples" | "map"> label="Kind" id="kind" value={web ? "web" : examples ? "examples" : chart ? "map" : kind} options={[...KINDS.map((k) => [k, kinds[k]] as const), ["examples", "Examples"], ["web", "Web API"], ["map", "Map"]]} pick={(k) => patch({ filter: "", open: [], web: k === "web" ? "" : undefined, examples: k === "examples" ? 30 : undefined, chart: k === "map" ? "" : undefined, ...(k !== "web" && k !== "examples" && k !== "map" && { kind: k }) })} />
        <div className="field">
          <Icon name="search" />
          <input data-ui="library-filter" aria-label={web ? "Filter the web API" : examples ? "Search the examples" : chart ? "Find a class" : `Filter ${kinds[kind].toLowerCase()}`} placeholder={chart ? "Find a class" : "Filter"} spellCheck={false} value={filter} onChange={(e) => patch({ filter: e.target.value })} />
        </div>
      </div>
      {web ? <WebList /> : examples ? <ExampleList /> : chart ? <EngineMap /> : <>
      <Waiting of={read} rows={12} />
      {read.data && !items.length && (
        <div className="empty" data-ui="library-empty">
          <p>{needle ? <>No {kinds[kind].toLowerCase()} with “{filter.trim()}” in the name.</> : <>No {kinds[kind].toLowerCase()} yet. They come with the next update.</>}</p>
          {needle && !settings.showHidden && <button type="button" className="button" data-ui="show-hidden" onClick={() => save({ showHidden: true })}>Look in deprecated and internal too</button>}
        </div>
      )}
      {groups.map((group) => {
        const list = byFolder ? items.filter((it) => it.group === group) : items;
        return (
          <section className="rows" key={`${kind}:${group}`} aria-label={byFolder ? folderName(group || "other") : kinds[kind]}>
            {byFolder && <h2>{folderName(group || "other")}</h2>}
            <Capped name={`${kind}:${group}`} items={list} limit={byFolder ? 12 : 120}>
              {(it) => (
                <button type="button" className="row" key={it.name} data-ui="library-item" data-name={it.name} data-ref={JSON.stringify({ kind, name: it.name })} onClick={() => open({ kind, name: it.name })}>
                  <KindIcon kind={kind} name={it.name} />
                  <span className="name" translate="no"><b className={kind === "guide" ? "words" : undefined}>{kind === "guide" ? <Words text={it.name} /> : it.name}</b></span>
                  <span className="about"><Words text={it.summary} first /></span>
                  <span className="marks">{it.deprecated && <span className="flagged">Deprecated</span>}</span>
                </button>
              )}
            </Capped>
          </section>
        );
      })}
      </>}
    </div>
  );
}
