import { useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { linux, message } from "../api";
import { Layer } from "../Layers";
import { Button, Icon, IconButton, useUI, walk } from "../ui";
import { interfaceCodes } from "./interface";
import { byRegion, isRough, matches, named, pickLanguage, type Named } from "./languages";
import { getPages, removePages, showOriginal, tryAgain, useTranslator } from "./translator";

const megabytes = (bytes: number) => Math.round(bytes / 1_048_576);

export function LanguageSettings() {
  const { settings, save, toast } = useUI();
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const button = useRef<HTMLButtonElement>(null);
  const { code, packs, pages, progress, error } = useTranslator();
  const known = useMemo(() => [...new Set(["en", ...interfaceCodes])].map(named).sort((a, b) => a.english.localeCompare(b.english)), []);
  const found = known.filter((it) => matches(it, q));
  // The part of the world the reader's language belongs to comes first.
  const regions = byRegion(known).sort((a, b) => Number(b.list.some((it) => it.code === code)) - Number(a.list.some((it) => it.code === code)));
  const chosen = named(code);
  const pack = packs?.find((p) => p.code === code);
  const close = () => {
    setOpen(false);
    setQ("");
  };
  const choose = (language: string) => {
    save({ language });
    close();
  };
  const row = (language: string, own: string, note: string) => (
    <button type="button" className="row language" key={language || "windows"} data-ui="language" data-name={language || "windows"} aria-pressed={settings.language === language} onClick={() => choose(language)}>
      {settings.language === language ? <Icon name="check" /> : <i />}
      <span className="name" translate={language ? "no" : undefined} lang={language || undefined}>{own}</span>
      <span className="about" translate="no">{note}</span>
      <span className="marks">{language && language !== "en" && (packs?.some((p) => p.code === language) ? "Menus and pages" : isRough(language) ? <span className="flagged">Rough</span> : "Menus only")}</span>
    </button>
  );
  const line = (it: Named) => row(it.code, it.own, it.english === it.own ? "" : it.english);
  return (
    <section aria-label="Language">
      <h2>Language</h2>
      <div className="setting">
        <span>Menus and pages<small>Pages are translated on this computer. Names and code stay in English.</small></span>
        <button type="button" ref={button} className="button" data-ui="language-open" aria-haspopup="dialog" onClick={() => setOpen(true)}>
          <Icon name="chevron" /><span translate="no">{chosen.own}</span>
        </button>
      </div>
      {open && createPortal(
        <Layer id="languages" label="Language" gizmo="gzm-picker" className="dialog languages" from={button.current} first="language-filter" close={close}>
          <div className="languages-body" onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); close(); } else walk(e, '[data-ui="language"]'); }}>
            <div className="languages-head">
              <div className="field">
                <Icon name="search" />
                <input data-ui="language-filter" data-cmp="cmp-filter" aria-label="Find a language" placeholder="Find a language" spellCheck={false} value={q} onChange={(e) => setQ(e.target.value)} />
              </div>
              <IconButton id="languages-close" cmp="cmp-close" icon="close" label="Close" keys="Esc" act={close} />
            </div>
            <div className="language-list rows" data-cmp="cmp-list">
              {!q && row("", linux ? "System language" : "As in Windows", named(pickLanguage(navigator.languages, interfaceCodes)).own)}
              {!q && [...new Set([code, "en"])].map((c) => line(named(c)))}
              {q ? found.map(line) : regions.map((r) => (
                <section key={r.name} aria-label={r.name} data-ui="language-region">
                  <h3>{r.name}</h3>
                  {r.list.map(line)}
                </section>
              ))}
              {!found.length && <p className="muted">{`No language matches “${q.trim()}”.`}</p>}
            </div>
          </div>
        </Layer>,
        document.querySelector(".app") ?? document.body,
      )}
      {isRough(code) && <p className="muted small" data-ui="language-rough">A small model made these texts, so some words can be wrong.</p>}
      {pack && pages !== "ready" && (
        <div className="setting" data-ui="language-pages">
          <span>
            Pages stay in English until you get the language.
            <small>{error || `${megabytes(pack.bytes)} MB, only once. It comes from Mozilla, and then it works without internet.`}</small>
            {pages === "getting" && <progress aria-label={`Getting ${chosen.own}`} max={1} value={progress} />}
          </span>
          <Button className="button primary" data-ui="language-get" disabled={pages === "getting"} onClick={() => void (pages === "failed" ? tryAgain() : getPages())}>
            {pages === "getting" ? `Getting ${chosen.own}, ${Math.round(progress * 100)}%` : pages === "failed" ? "Try again" : `Get ${chosen.own}`}
          </Button>
        </div>
      )}
      {packs?.filter((p) => p.ready).map((p) => {
        const it = named(p.code);
        return (
          <div className="setting" key={p.code} data-ui="language-here" data-name={p.code}>
            <span><span translate="no">{it.own}</span><small>{megabytes(p.bytes)} MB</small></span>
            <Button className="button quiet" data-ui="language-remove" data-name={p.code} onClick={() => removePages(p.code).then(() => toast({ text: `${it.own} was removed from this computer`, tone: "good" }), (e) => toast({ text: message(e), tone: "bad" }))}>
              {`Remove ${it.own} from this computer`}
            </Button>
          </div>
        );
      })}
    </section>
  );
}

/** On a page of the documentation: that a computer translated it, and the way to what a person wrote. */
export function Translated() {
  const { pages, original, code, error } = useTranslator();
  const { go } = useUI();
  if (code === "en" || pages === "none") return null;
  if (pages === "failed") return <p className="muted small translated" data-ui="translated" role="status">This page could not be translated, so it is in English. <small>{error}</small> <button type="button" className="link" data-ui="translate-again" onClick={() => void tryAgain()}>Try again</button></p>;
  if (pages !== "ready") return <p className="translated"><button type="button" className="button quiet" data-ui="translate-get" onClick={() => go({ page: "settings" })}>{`Get ${named(code).own}`}</button></p>;
  return (
    <p className="muted small translated" data-ui="translated">
      {!original && <span>Translated on this computer</span>}
      <button type="button" className="link" data-ui="translate-original" aria-pressed={original} onClick={() => showOriginal(!original)}>{original ? "Show the translation" : "Show the original"}</button>
    </p>
  );
}
