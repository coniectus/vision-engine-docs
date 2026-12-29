import { useEffect, useRef, useState } from "react";
import { call, desktop, host, message, type Ref, type Scope, type Written } from "./api";
import { amount, asRef, bytes, idOf, takesAlong } from "./logic";
import type { Look } from "./icons/pick";
import { byKeys, focusOn } from "./motion";
import { Button, Capped, Code, Fold, Icon, KindIcon, LookIcon, Problem, Segments, Syntax, useData, useUI, Waiting, walk } from "./ui";

/** Stands for the folder in paths and settings until there is one. */
const SOMEWHERE = "YOUR-FOLDER";
const FORMATS: Record<string, Look> = { "luau-types": "editor green", json: "braces yellow", typescript: "typescript blue", app: "web cyan", vdp: "vision cyan" };

export function ExportPage() {
  const { route, patch, settings, save, toast, copy } = useUI();
  const list = useData("export.list", {});
  const formats = list.data?.formats ?? [];
  const format = formats.find((f) => f.id === (route.format ?? settings.seen.exportFormat)) ?? formats[0];
  const folder = (settings.seen.exportFolder ?? "").trim();
  const whole = format?.id === "vdp";
  const blocks = format?.blocks;
  const picked = blocks ? (route.blocks ?? ["game", "message"]).filter((id) => blocks.some((b) => b.id === id)) : [];
  const roots = whole || blocks ? [] : (route.roots ?? []);
  const some = !whole && !blocks && (roots.length > 0 || !!route.choosing);
  const scope: Scope = blocks ? { blocks: picked } : roots.length ? { roots: roots.map((r) => ({ kind: r.kind, name: r.name })), withRelated: !route.alone } : { all: true };
  const waiting = blocks ? !picked.length : some && !roots.length;
  // The folder only appears in the texts, so the files are made again once its name is finished.
  const shownFolder = useRested(folder, 400);
  const preview = useData("export.preview", { format: format?.id ?? "", scope, folder: shownFolder || SOMEWHERE }, { enabled: !!format && !waiting, delay: 120, keep: true });
  const wanted = JSON.stringify([format?.id, scope]);
  const made = useRef("");
  if (preview.data && !preview.loading) made.current = wanted;
  const ready = !waiting && !!preview.data && made.current === wanted;
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState("");
  const [written, setWritten] = useState<Written>();
  const field = useRef<HTMLInputElement>(null);
  const act = useRef<HTMLDivElement>(null);
  const data = waiting ? undefined : preview.data;

  const reset = () => {
    setWritten(undefined);
    setFailed("");
  };
  const change = (next: Parameters<typeof patch>[0]) => {
    patch(next);
    reset();
  };
  const setFolder = (exportFolder: string) => {
    save({ seen: { ...settings.seen, exportFolder } });
    reset();
  };
  /** The window opens the system folder picker. A browser has none, so there the path is typed. */
  async function pick() {
    if (!desktop) return field.current?.focus();
    try {
      const path = await host.folder();
      if (path) setFolder(path);
    } catch (e) {
      setFailed(message(e));
    }
  }
  async function write() {
    if (busy || !ready || !format || !folder) return;
    if (document.activeElement?.closest(".problem")) focusOn(act.current?.querySelector<HTMLElement>('[data-ui="write"]'), byKeys());
    reset();
    setBusy(true);
    try {
      const result = await call("export.write", { format: format.id, scope, folder });
      setWritten(result);
      // The page itself says it, so a message is only for somebody who went on.
      if (!act.current) toast({ text: `${amount(result.files.length, "file")} exported`, tone: "good", ...(desktop ? { label: "Open folder", act: () => reveal(result.folder) } : { label: "Copy path", act: () => copy(result.folder) }) });
    } catch (e) {
      setFailed(message(e));
      toast({ text: "The export did not finish", tone: "bad", label: "Try again", act: () => void write() });
    } finally {
      setBusy(false);
    }
  }
  const reveal = (path: string) => void host.reveal(path).catch((e) => toast({ text: message(e), tone: "bad" }));

  if (!format) return <><h1>Export</h1><Waiting of={list} /></>;
  return (
    <div className="export">
      <div className="page-head"><h1>Export</h1></div>
      <div className="target" ref={act}>
        <div className="with-button">
          <Button className={folder ? "button" : "button primary"} data-ui="pick-folder" disabled={busy} onClick={() => void pick()}><Icon name="folder" />{folder ? "Change" : "Pick a folder"}</Button>
          <input ref={field} data-ui="folder" aria-label="Folder" value={settings.seen.exportFolder ?? ""} placeholder="or type its path, like C:\Projects\types" spellCheck={false} readOnly={busy} onChange={(e) => setFolder(e.target.value)} onKeyDown={(e) => e.key === "Enter" && void write()} />
        </div>
        <Button className={folder ? "button primary" : "button"} data-ui="write" disabled={!ready || busy || !folder} onClick={() => void write()}>
          {busy ? "Exporting" : waiting ? (blocks ? "Choose a part first" : "Choose an entry first") : !folder ? "Pick a folder first" : ready ? `Export ${amount(data!.files.length, "file")}` : preview.error ? "Export" : "Getting ready"}
        </Button>
      </div>
      {/* This place keeps its height, so nothing below it moves when an export ends. */}
      <div className="outcome">
        {failed ? <Problem text={failed} retry={() => void write()} />
          : written ? (
            <div className="written" data-ui="written" role="status">
              <Icon name="check" />
              <div>
                <p>Saved in <code>{written.folder}</code> <button type="button" className="link" data-ui="export-folder" onClick={() => (desktop ? reveal(written.folder) : copy(written.folder))}>{desktop ? "Open folder" : "Copy path"}</button></p>
                {written.kept.length > 0 && <p className="muted">Your {amount(written.kept.length, "changed file")} moved to a “replaced” folder beside {written.kept.length === 1 ? "it" : "them"}.</p>}
              </div>
            </div>
          ) : <p className="muted" role="status">{busy ? "Writing the files. This can take a few seconds." : "Files you changed yourself are kept in a “replaced” folder."}</p>}
      </div>
      <div className="export-grid">
        <div className="export-choices">
          <div className="formats" role="radiogroup" aria-label="Format" onKeyDown={(e) => walk(e, '[role="radio"]')}>
            {formats.map((f) => (
              <button type="button" role="radio" key={f.id} className="format" data-ui={`format-${f.id}`} aria-checked={f.id === format.id} disabled={busy} onClick={() => { change({ format: f.id }); save({ seen: { ...settings.seen, exportFormat: f.id } }); }}>
                <LookIcon look={FORMATS[f.id] ?? "document blue"} />
                <b>{f.title}</b>
                <span>{f.forWhom}</span>
              </button>
            ))}
          </div>
          {blocks ? (
            <fieldset className="blocks">
              <legend>What it can do</legend>
              {blocks.map((b) => (
                <label className="setting" key={b.id}>
                  <span>{b.title}<small>{b.about}</small></span>
                  <input type="checkbox" role="switch" data-ui={`block-${b.id}`} checked={picked.includes(b.id)} disabled={busy} onChange={() => change({ blocks: picked.includes(b.id) ? picked.filter((id) => id !== b.id) : blocks.map((x) => x.id).filter((id) => id === b.id || picked.includes(id)) })} />
                </label>
              ))}
              <p className="muted small">The app you get runs on your computer and needs a key that you make for your game. Put it only into that app. Vision Engine Docs never asks for it.</p>
            </fieldset>
          ) : whole ? (
            <p className="muted small">Always the whole library.</p>
          ) : (
            <Segments label="How much" id="scope" value={some ? "some" : "all"} options={[["all", "Whole library"], ["some", "Chosen entries"]]} pick={(v) => change(v === "all" ? { roots: undefined, choosing: false } : { choosing: true, filter: "" })} />
          )}
          {some && <Chooser roots={roots} set={(next) => change({ roots: next, choosing: true, filter: "" })} />}
          {roots.length > 0 && (
            <>
              <label className="setting">
                <span>With everything {roots.length === 1 ? "it needs" : "they need"}</span>
                <input type="checkbox" role="switch" data-ui="related" checked={!route.alone} onChange={() => change({ alone: !route.alone })} />
              </label>
              {data && !preview.loading && <p className="muted small" data-ui="takes-along" role="status">{takesAlong(roots.map((r) => r.name), data.entries, !route.alone)}.</p>}
            </>
          )}
        </div>
        <div className="export-preview" data-ui="preview" aria-busy={preview.loading} data-stale={preview.loading && data ? "" : undefined}>
          {waiting ? <p className="empty">{blocks ? "Choose what the app can do to see its files." : "Choose an entry to see its files."}</p> : !data && <Waiting of={preview} rows={10} text={some ? "Getting the files ready." : "Getting the whole library ready. This can take a few seconds."} />}
          {data && (
            <>
              <section aria-label="What you get">
                <h2>What you get</h2>
                <Capped name="files" items={data.files} limit={8}>
                  {(f) => (
                    <Fold key={f.path} name={`file:${f.path}`} ui="file" label={<><code>{f.path}</code><span className="muted">{bytes(f.bytes)}</span></>}>
                      <pre className="head-of" tabIndex={0} aria-label={`First lines of ${f.path}`}><Syntax text={f.head} /></pre>
                    </Fold>
                  )}
                </Capped>
                <p className="muted small">{blocks ? amount(data.entries, "part") : amount(data.entries, "entry", "entries")}.{format.needs.length > 0 && <> <span>{`Needs ${format.needs.join(", ")}.`}</span></>}</p>
              </section>
              <section aria-label="How to use it">
                <h2>How to use it</h2>
                <ol className="steps">
                  {data.howTo.map((s, i) => (
                    <li key={i}>
                      <b>{i === 0 && !folder ? "Pick a folder" : s.title}</b>
                      <p>{i === 0 && !folder ? "The files go into the folder you pick." : s.text}</p>
                      {s.code && <Code text={readable(s.code)} id="copy-step" language={blocks ? "shell" : "json"} />}
                      {s.code && !folder && !blocks && <p className="muted small">{SOMEWHERE} becomes the real path once you pick a folder.</p>}
                    </li>
                  ))}
                </ol>
              </section>
              {blocks && <p className="muted small">The key needs only: <code translate="no">{[...new Set(blocks.filter((b) => picked.includes(b.id)).flatMap((b) => b.scopes))].sort().join(", ") || "nothing"}</code></p>}
              {!blocks && <section aria-label="In your code">
                <h2>In your code</h2>
                <Code text={data.example.code} language={data.example.language} title={data.example.language} />
                <p className="muted">{data.example.explains}</p>
              </section>}
            </>
          )}
        </div>
      </div>
    </div>
  );
}

/** A value once it has stayed the same for a while. */
function useRested<T>(value: T, delay: number): T {
  const [rested, setRested] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setRested(value), delay);
    return () => clearTimeout(timer);
  }, [value]);
  return rested;
}

/** Settings arrive as one long JSON line. Broken over lines they fit the window and still paste. */
function readable(code: string): string {
  try {
    return JSON.stringify(JSON.parse(code), null, 2);
  } catch {
    return code;
  }
}

function Chooser({ roots, set }: { roots: Ref[]; set: (r: Ref[]) => void }) {
  const { route, patch, settings } = useUI();
  const field = useRef<HTMLInputElement>(null);
  const q = (route.filter ?? "").trim();
  const found = useData("search", { q, kinds: ["class", "enum", "datatype", "library", "global"], limit: 30, hidden: settings.showHidden }, { enabled: !!q, delay: 60, keep: true });
  const refs = q ? (found.data?.hits ?? []).filter((h) => !h.owner).map(asRef) : roots.length ? [] : settings.recent.filter((r) => r.kind !== "guide").map((r) => ({ kind: r.kind, name: r.name }));
  const chosen = new Set(roots.map(idOf));
  const list = refs.filter((r, i) => !chosen.has(idOf(r)) && refs.findIndex((x) => idOf(x) === idOf(r)) === i).slice(0, 7);
  const back = () => field.current?.focus();
  return (
    <div className="chooser" onKeyDown={(e) => walk(e, '[data-ui="scope-result"]')}>
      {roots.length > 0 && (
        <ul className="chips" aria-label="Chosen entries">
          {roots.map((r) => (
            <li key={idOf(r)}>
              <button type="button" className="chip" data-ui="scope-chip" data-name={r.name} aria-label={`Remove ${r.name}`} data-tip={`Remove ${r.name}`} onClick={() => { set(roots.filter((x) => x !== r)); back(); }}>
                <KindIcon kind={r.kind} name={r.name} /><span>{r.name}</span><Icon name="close" />
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="field">
        <Icon name="search" />
        <input ref={field} autoFocus={!roots.length} data-ui="scope-search" aria-label="Entry to export" placeholder={roots.length ? "Add another" : "Part, TweenService, CFrame"} spellCheck={false} value={route.filter ?? ""} onChange={(e) => patch({ filter: e.target.value })} onKeyDown={(e) => e.key === "Backspace" && !route.filter && roots.length > 0 && set(roots.slice(0, -1))} />
      </div>
      {list.map((r) => (
        <button type="button" key={idOf(r)} className="row" data-ui="scope-result" data-name={r.name} onClick={() => { set([...roots, r]); back(); }}>
          <KindIcon kind={r.kind} name={r.name} /><span className="name"><b>{r.name}</b></span>
        </button>
      ))}
      {q && found.data && !found.loading && !list.length && <p className="muted">{refs.length ? "Already chosen." : `Nothing is called “${q}”.`}</p>}
      {found.error && <Problem text={found.error} retry={found.retry} />}
    </div>
  );
}
