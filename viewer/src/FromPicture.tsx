import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { desktop, host, linux, message } from "./api";
import { hideKeys, pieces, showKeys, type Picture } from "./reading";
import { hold, readPicture } from "./screen";
import { useUI } from "./ui";

/** Only Windows lets the app read a part of the screen. A pasted picture works everywhere. */
export const canPick = desktop && !linux;

/** Asked once, before the screen is read for the first time. Both answers weigh the same. */
export function Question({ done }: { done: (yes: boolean) => void }) {
  const { settings } = useUI();
  const head = useRef<HTMLHeadingElement>(null);
  useEffect(() => head.current?.focus({ preventScroll: true }), []);
  return (
    <section className="ask" data-ui="screen-question" aria-labelledby="screen-ask" onKeyDown={(e) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      done(false);
    }}>
      <h1 id="screen-ask" ref={head} tabIndex={-1}>Read text from your screen?</h1>
      <ul>
        <li>{`When you press ${settings.screenKeys}, you draw a box on your screen.`}</li>
        <li>The app takes a quick picture of the box and reads the text in it. When you close the text, the picture is gone.</li>
        <li>All of this happens on this computer. Nothing is sent. It works without internet too.</li>
        <li>You see the text first. You can fix it or close it.</li>
        <li>It never reads by itself. You can turn it off in Settings.</li>
      </ul>
      <p className="muted">Copy and paste still works. You do not need this.</p>
      <div className="even">
        <button type="button" className="button" data-ui="screen-no" onClick={() => done(false)}>No, thanks</button>
        <button type="button" className="button" data-ui="screen-yes" onClick={() => done(true)}>Turn it on</button>
      </div>
    </section>
  );
}

function Shot({ picture }: { picture: Picture }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useLayoutEffect(() => {
    const el = canvas.current!;
    el.width = picture.width;
    el.height = picture.height;
    // Each dot of the picture is one of the screen, so that small letters stay sharp.
    el.style.width = `${picture.width / devicePixelRatio}px`;
    el.getContext("2d")!.putImageData(new ImageData(picture.data as ImageDataArray, picture.width, picture.height), 0, 0);
    // A canvas without a size holds no picture.
    return () => void (el.width = el.height = 0);
  }, [picture]);
  return <canvas ref={canvas} className="shot" role="img" aria-label="The picture" />;
}

/** Shows what was read beside the picture. Nothing is done with it before a button is pressed. */
export function ReadPage({ picture, explain }: { picture: Picture; explain: (text: string) => void }) {
  const { settings, save, toast } = useUI();
  const [text, setText] = useState<string>();
  const [keys, setKeys] = useState<string[]>([]);
  const [error, setError] = useState<string>();
  const head = useRef<HTMLHeadingElement>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    let live = true;
    setText(undefined);
    setError(undefined);
    head.current?.focus({ preventScroll: true });
    const reading = readPicture(picture);
    reading.text.then((read) => {
      if (!live) return;
      const safe = hideKeys(read);
      setKeys(safe.keys);
      setText(safe.text);
    }, (e) => live && setError(message(e)));
    return () => {
      live = false;
      reading.stop();
    };
  }, [picture]);
  const marked = useMemo(() => pieces(text ?? ""), [text]);
  const unread = marked.some((p) => p.look === "unread");
  const close = () => hold(undefined);
  const empty = text !== undefined && !text.trim() && !keys.length;
  const copy = async () => {
    const plain = text!;
    const done = canPick ? await host.screen.copy(plain).catch(() => false) : await navigator.clipboard.writeText(plain).then(() => true, () => false);
    toast(done ? { text: "Text copied", tone: "good" } : { text: "The clipboard is in use. Nothing was copied.", tone: "bad", label: "Try again", act: () => void copy() });
  };
  const off = () => {
    save({ screen: false });
    close();
    toast({ text: "Reading from the screen is off", tone: "good", label: "Undo", act: () => save({ screen: true }) });
  };
  return (
    <div className="explain" data-ui="read" onKeyDown={(e) => {
      if (e.key === "Escape") {
        e.preventDefault();
        close();
      } else if (e.key === "Enter" && e.ctrlKey && text?.trim()) {
        e.preventDefault();
        explain(text);
      }
    }}>
      <h1 ref={head} tabIndex={-1}>Is this right?</h1>
      {!empty && !error && <p className="muted">Compare it with the picture and fix mistakes. Look at the numbers: 0, 6, 8 and 9 are easy to mix up.</p>}
      <Shot picture={picture} />
      {text === undefined && !error && <p role="status">Reading the text</p>}
      {error && <p role="alert">{error}</p>}
      {empty && <p role="status">No text found. Try again with a larger part of the script.</p>}
      {text !== undefined && !empty && (
        <>
          <div className="check">
            <pre aria-hidden="true">{marked.map((p, i) => (p.look ? <mark key={i} className={p.look}>{p.text}</mark> : p.text))}{"\n"}</pre>
            <textarea ref={field} data-ui="read-text" aria-label="Text from the picture" translate="no" spellCheck={false} autoComplete="off" autoCapitalize="off" value={text} onChange={(e) => setText(e.target.value)} />
          </div>
          <p className="muted">Numbers are underlined. Please check each one.{unread && <> A marked ? was hard to read.</>}</p>
          {keys.length > 0 && <div className="actions"><p>A key or password was hidden.</p><button type="button" className="button quiet" data-ui="read-show" onClick={() => { setText(showKeys(text, keys)); setKeys([]); field.current?.focus(); }}>Show it</button></div>}
        </>
      )}
      <div className="actions">
        {!empty && !error && <button type="button" className="button primary" data-ui="read-explain" data-tip="Explain  Ctrl+Enter" disabled={!text?.trim()} onClick={() => explain(text!)}>Explain</button>}
        {!empty && !error && <button type="button" className="button" data-ui="read-copy" disabled={!text?.trim()} onClick={() => void copy()}>Copy</button>}
        <button type="button" className="button" data-ui="read-close" onClick={close}>Close</button>
        {canPick && settings.screen && <button type="button" className="button quiet" data-ui="read-off" onClick={off}>Turn this off</button>}
      </div>
      <p className="muted">The picture and the text are not saved.</p>
    </div>
  );
}
