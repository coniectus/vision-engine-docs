import { memo, startTransition, useEffect, useMemo, useRef, useState } from "react";
import { host, message, type Calls, type Ref, type Said, type Side } from "./api";
import { lexLines, type Token } from "./logic";
import type { Span } from "./markdown";
import { useWords } from "./language/translator";
import { canPick, Question, ReadPage } from "./FromPicture";
import { hold, pastedPicture, pictureFrom, useShot } from "./screen";
import { Icon, Segments, useData, useUI, Waiting } from "./ui";

/** Letters the docs read at most. */
const LONGEST = 200_000;
/** Lines that are there at once. The others follow while the first ones can already be read. */
const FIRST = 120;
/** Pages that stand in almost every script and tell nothing new. */
const PLAIN = new Set(["script", "game", "Instance.Parent", "ServiceProvider.GetService"]);
const EXAMPLE = `-- A pad that makes you run faster for 5 seconds
local Players = game:GetService("Players")
local pad = script.Parent

pad.Touched:Connect(function(hit)
	local humanoid = hit.Parent:FindFirstChildOfClass("Humanoid")
	if not humanoid then return end
	local player = Players:GetPlayerFromCharacter(hit.Parent)

	humanoid.WalkSpead = 32
	wait(5)
	humanoid.WalkSpeed = 16
end)`;

type Answer = Calls["explain"][1];
interface Notes {
  said: Said[];
  wrong: Said[];
  old: Answer["old"];
}
const NONE: Notes = { said: [], wrong: [], old: [] };

const nameOf = (r: Ref) => (r.kind === "global" && r.member ? r.member : r.member ? `${r.name}.${r.member}` : r.name);
const aged = (it: Answer["old"][number]) => {
  const [name, now] = [it.name, it.now ?? ""].map((full) => full.split("."));
  if (!it.name) return it.text;
  // The same owner is said once, the way people write it in a script.
  return it.now ? `\`${name.at(-1)}\` is old. Use \`${now.length > 1 && now[0] === name[0] ? now.slice(1).join(".") : it.now}\` now.` : `\`${name.at(-1)}\` is old. ${it.text}`;
};

/** Only words and code. A script can hold any text, so nothing in it becomes a link or a picture. */
function Sentence({ text }: { text: string }) {
  const { spans, translated } = useWords(text);
  const draw = (list: Span[]): React.ReactNode[] =>
    list.map((s, i) => ("spans" in s ? draw(s.spans) : s.t === "code" ? <code key={i}>{s.text}</code> : s.t === "ref" ? s.label : s.t === "media" ? "" : s.text));
  return <span translate="no" lang={translated ? undefined : "en"}>{draw(spans)}</span>;
}

function Pages({ pages }: { pages: Ref[] }) {
  const { open } = useUI();
  const shown = [...new Map(pages.map((p) => [nameOf(p), p] as const)).entries()].filter(([name]) => !PLAIN.has(name)).slice(0, 3);
  if (!shown.length) return null;
  return <p className="pages">{shown.map(([name, ref]) => <button type="button" key={name} className="link" translate="no" data-ui="explain-page" data-name={name} data-ref={JSON.stringify(ref)} onClick={() => open(ref)}>{name}</button>)}</p>;
}

/** A long line goes on under its own start, a little further in. */
const hanging = (code: Token[]) => {
  const before = /^\s*/.exec(code[0]?.text ?? "")![0].replaceAll("\t", "    ").length + 2;
  return { paddingInlineStart: `${before}ch`, textIndent: `-${before}ch` };
};

const Line = memo(function Line({ no, code, notes }: { no: number; code: Token[]; notes: Notes }) {
  const { said, wrong, old } = notes;
  return (
    <li className={wrong.length ? "line wrong" : old.length ? "line aged" : "line"} id={`line-${no}`} tabIndex={-1}>
      <span className="at">{no}</span>
      <pre style={hanging(code)}><code translate="no">{code.map((t, i) => (t.role ? <span key={i} className={`syn-${t.role}`}>{t.text}</span> : t.text))}</code></pre>
      <div className="say">
        {wrong.map((it, i) => <div key={`w${i}`} className="fault wrong"><Icon name="alert" /><div><Sentence text={it.text} /><Pages pages={it.pages} /></div></div>)}
        {old.map((it, i) => <div key={`o${i}`} className="fault aged"><Icon name="update" /><div><Sentence text={aged(it)} /><Pages pages={it.pages} /></div></div>)}
        {said.map((it, i) => <div key={i}><Sentence text={it.text} /><Pages pages={it.pages} /></div>)}
      </div>
    </li>
  );
});

function Script({ text, answer }: { text: string; answer: Answer }) {
  const [all, setAll] = useState(false);
  useEffect(() => startTransition(() => setAll(true)), []);
  const lines = useMemo(() => lexLines(text), [text]);
  const notes = useMemo(() => {
    const by = new Map<number, Notes>();
    const at = (line: number) => by.get(line) ?? by.set(line, { said: [], wrong: [], old: [] }).get(line)!;
    for (const it of answer.lines) at(it.line).said.push(it);
    for (const it of answer.mistakes) at(it.line).wrong.push(it);
    for (const it of answer.old) at(it.line).old.push(it);
    return by;
  }, [answer]);
  return (
    <ol className="script" aria-label="The script" style={{ "--digits": `${Math.max(2, String(lines.length).length) * 0.6 + 0.4}rem` } as React.CSSProperties}>
      {(all ? lines : lines.slice(0, FIRST)).map((code, i) => <Line key={i} no={i + 1} code={code} notes={notes.get(i + 1) ?? NONE} />)}
    </ol>
  );
}

const jump = (line: number) => {
  const row = document.getElementById(`line-${line}`);
  row?.scrollIntoView({ block: "center" });
  row?.focus({ preventScroll: true });
};

function Finds({ answer }: { answer: Answer }) {
  const [all, setAll] = useState(false);
  const list = [...answer.mistakes.map((it) => ({ line: it.line, text: it.text, wrong: true })), ...answer.old.map((it) => ({ line: it.line, text: aged(it), wrong: false }))];
  const only = answer.only && <p className="only"><Sentence text={answer.only.text} /></p>;
  if (!list.length) return <div><p className="muted">No mistakes found.</p>{only}</div>;
  const few = all || list.length <= 10 ? list : list.slice(0, 8);
  return (
    <div className="finds">
      {few.map((it, i) => (
        <button type="button" key={i} className={it.wrong ? "found wrong" : "found aged"} data-ui="explain-find" data-name={String(i)} onClick={() => jump(it.line)}>
          <Icon name={it.wrong ? "alert" : "update"} />
          <span className="at">Line {it.line}</span>
          <Sentence text={it.text} />
        </button>
      ))}
      {few.length < list.length && <div><button type="button" className="button quiet" data-ui="explain-all" onClick={() => setAll(true)}>Show all {list.length}</button></div>}
      {only}
    </div>
  );
}

const SIDES: readonly (readonly [Side, string])[] = [["unknown", "Not sure"], ["server", "Server"], ["client", "Client"]];

export function ExplainPage() {
  const { route, patch, go, settings, save, toast } = useUI();
  const shot = useShot();
  const [asking, setAsking] = useState(false);
  const { draft = "", script } = route;
  const side = route.side ?? "unknown";
  const field = useRef<HTMLTextAreaElement>(null);
  const read = useData("explain", { text: script ?? "", side }, { enabled: script !== undefined, keep: true });
  useEffect(() => {
    if (script === undefined) field.current?.focus({ preventScroll: true });
  }, [script === undefined]);

  const long = draft.length > LONGEST;
  const start = (text: string) => {
    const clean = text.replace(/\r\n?/g, "\n").replace(/\s+$/, "");
    if (clean && clean.length <= LONGEST) go({ page: "explain", draft: clean, script: clean, side });
  };
  const pick = () => void host.screen.pick().catch((e) => toast({ text: message(e), tone: "bad" }));
  const answered = (yes: boolean) => {
    setAsking(false);
    if (!yes) return;
    save({ screen: true });
    toast({ text: `It is on. Press ${settings.screenKeys} in any program.`, tone: "good" });
  };
  // The picture is let go with this page.
  useEffect(() => () => hold(undefined), []);
  const safe = <p className="muted">Only read, never run. It stays on this computer.</p>;

  if (shot) return <ReadPage picture={shot} explain={(text) => { hold(undefined); start(text); }} />;
  if (asking) return <Question done={answered} />;
  if (script === undefined)
    return (
      <div className="explain" data-ui="explain">
        <div className="page-head"><h1>Explain a script</h1></div>
        <textarea ref={field} className="paste" data-ui="explain-text" aria-label="Script" placeholder="Paste a script, or a picture of one" spellCheck={false} autoComplete="off" autoCapitalize="off" value={draft} onChange={(e) => patch({ draft: e.target.value })} onPaste={(e) => {
          const file = [...e.clipboardData.files].find((f) => f.type.startsWith("image/"));
          if (e.clipboardData.getData("text/plain")) return;
          if (file) e.preventDefault();
          (file ? pictureFrom(file) : pastedPicture()).then(hold, (why) => toast({ text: message(why), tone: "bad" }));
        }} onKeyDown={(e) => {
          if (e.key !== "Enter" || !e.ctrlKey || e.nativeEvent.isComposing) return;
          e.preventDefault();
          start(draft);
        }} />
        <div className="actions">
          <button type="button" className="button primary" data-ui="explain-start" data-tip="Explain  Ctrl+Enter" disabled={!draft.trim() || long} onClick={() => start(draft)}>Explain</button>
          {!draft && <button type="button" className="button" data-ui="explain-example" onClick={() => start(EXAMPLE)}>Try an example</button>}
          {canPick && <button type="button" className="button" data-ui="explain-screen" data-tip={settings.screen ? `Read from screen  ${settings.screenKeys}` : undefined} onClick={() => (settings.screen ? pick() : setAsking(true))}>Read from screen</button>}
          {long && <p role="status">This script is too long. 200,000 letters are the most.</p>}
        </div>
        {safe}
      </div>
    );
  return (
    <div className="explain" data-ui="explain">
      <div className="page-head">
        <h1>Explain a script</h1>
        <div className="side"><span>Runs on</span><Segments label="Runs on" id="explain-side" value={side} options={SIDES} pick={(v) => patch({ side: v })} /></div>
        <div className="tools">
          <button type="button" className="button" data-ui="explain-change" onClick={() => patch({ script: undefined })}>Change</button>
          <button type="button" className="button" data-ui="explain-clear" onClick={() => patch({ script: undefined, draft: undefined })}>Clear</button>
        </div>
      </div>
      <Waiting of={read} rows={8} />
      {read.data && <><Finds answer={read.data} /><Script key={script} text={script} answer={read.data} /></>}
      {safe}
    </div>
  );
}
