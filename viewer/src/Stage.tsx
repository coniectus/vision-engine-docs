import { createContext, useContext, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode, type RefObject } from "react";
import { host, message } from "./api";
import { BarButton, lengths, nextSpeed, Notice, SoundFace, usePlayback, VideoFace, type PlayState } from "./Deck";
import { idOf } from "./logic";
import { counted, FILTERS, following, mediaIn, mediaOf, mediaSettings, nameOf, nearest, smallWidth, visible, wordOf, type Corner, type Media, type MediaKind } from "./media";
import { byKeys, firstControl, fly, focusOn, growing, handOver, settled } from "./motion";
import { Icon, useUI, type Glyph, type Route } from "./ui";

const GLYPHS: Record<MediaKind, Glyph> = { picture: "picture", animation: "picture", video: "video", sound: "sound", youtube: "video" };
/** An answer that takes longer counts as failed. */
const PATIENCE = 20_000;

/* ---------- What plays ---------- */

/** What a press on the resting picture asks for beside playing. */
interface Wish {
  at?: number;
  paused?: boolean;
  small?: boolean;
  full?: boolean;
  /** The control that takes the focus over. */
  focus?: string;
}
interface Playing {
  media: Media;
  /** The page it was started on, as it was last seen. */
  route: Route;
  /** Counts the starts, so that a new start is a new player. */
  turn: number;
  wish: Wish;
}
interface Slot {
  id: string;
  el: HTMLElement;
}
export interface Stage {
  now?: Playing;
  slot?: Slot;
  mini: boolean;
  start: (media: Media, wish?: Wish) => void;
  stop: () => void;
  claim: (slot: Slot) => void;
  release: (id: string) => void;
  enlarge: (media: Media, from: HTMLElement) => void;
  back: () => void;
  shrink: () => void;
  state: PlayState;
  rate: number;
  setRate: (rate: number) => void;
  loops: ReadonlySet<string>;
  loop: (address: string) => void;
  /** Used by the player alone. */
  player: RefObject<HTMLElement | null>;
  /** Where the player was before it changed its place, and which control gets the focus after. */
  from: RefObject<DOMRect | undefined>;
  hand: RefObject<{ cmp: string; seen: boolean } | undefined>;
  playing: () => boolean;
  setAway: (away: boolean) => void;
  setState: (state: PlayState) => void;
}
const Stages = createContext<Stage>(null!);
export const StageProvider = Stages.Provider;
const pageOf = (route: Route) => (route.ref ? idOf({ kind: route.ref.kind, name: route.ref.name }) : route.page);

/**
 * The one thing that plays. Its element lives outside the pages and never moves in the document, since a frame that
 * moves loads again. It lies over an empty place on its page, and in a corner when that place is gone.
 */
export function useStage(enlarge: Stage["enlarge"]): Stage & { hide: () => void } {
  const { route, go, settings } = useUI();
  const [now, setNow] = useState<Playing>();
  const [slot, setSlot] = useState<Slot>();
  const [away, setAwayNow] = useState(false);
  const [small, setSmall] = useState(false);
  const [state, setState] = useState<PlayState>("idle");
  const [rate, setRate] = useState(1);
  const [loops, setLoops] = useState<ReadonlySet<string>>(new Set());
  const player = useRef<HTMLElement>(null);
  const from = useRef<DOMRect>(undefined);
  const hand = useRef<{ cmp: string; seen: boolean }>(undefined);
  const held = useRef<Slot>(undefined);
  const returning = useRef(false);
  const keep = settings.seen.keepPlaying !== false;
  const sounding = () => player.current?.querySelector<HTMLMediaElement>("video, audio");
  const playing = () => {
    const el = sounding();
    return el ? !el.paused : !!player.current?.querySelector("iframe");
  };
  const moving = () => (from.current = player.current?.getBoundingClientRect());
  const setAway = (next: boolean) => {
    if (next !== away) moving();
    setAwayNow(next);
  };
  const stop = () => {
    sounding()?.pause();
    held.current = undefined;
    from.current = undefined;
    setSlot(undefined);
    setAwayNow(false);
    setSmall(false);
    setNow(undefined);
  };
  useEffect(() => {
    if (now && slot && pageOf(route) === pageOf(now.route) && now.route !== route) setNow({ ...now, route });
  }, [route, slot]);
  // The place on the page is gone. What does not go on in the corner ends here.
  useEffect(() => {
    if (now && !held.current && !(keep && (small || playing())) && document.visibilityState === "visible") stop();
  }, [slot]);
  return {
    now, slot, player, from, hand, playing, setAway, stop, enlarge, state, setState, rate, setRate, loops,
    mini: !!now && (!slot || small || (away && keep)),
    loop: (address) => setLoops((all) => new Set(all.has(address) ? [...all].filter((it) => it !== address) : [...all, address])),
    start: (media, wish = {}) => {
      hand.current = wish.focus ? { cmp: wish.focus, seen: byKeys() } : undefined;
      from.current = undefined;
      // Another one has its own place, so the old place is given up before the new one asks.
      if (now && (now.media.address !== media.address || pageOf(now.route) !== pageOf(route))) {
        held.current = undefined;
        setSlot(undefined);
      }
      setAwayNow(false);
      setSmall(!!wish.small);
      setState("warming");
      setNow((before) => ({ media, route, wish, turn: (before?.turn ?? 0) + 1 }));
    },
    claim: (next) => {
      if (held.current && held.current.id !== next.id) return;
      if (returning.current) moving();
      held.current = next;
      setAwayNow(false);
      if (returning.current) setSmall(false);
      setSlot(next);
      // A page that opens goes to its top first.
      if (returning.current) requestAnimationFrame(() => next.el.scrollIntoView({ block: "center" }));
      returning.current = false;
    },
    release: (id) => {
      if (held.current?.id !== id) return;
      moving();
      held.current = undefined;
      setSlot(undefined);
    },
    shrink: () => {
      moving();
      hand.current = { cmp: "cmp-back", seen: byKeys() };
      setSmall(true);
    },
    back: () => {
      hand.current = { cmp: now?.media.kind === "sound" ? "cmp-play" : "cmp-small", seen: byKeys() };
      if (slot) {
        slot.el.scrollIntoView({ block: "center" });
        moving();
        setAwayNow(false);
        return setSmall(false);
      }
      returning.current = true;
      if (now) go(now.route);
    },
    hide: () => {
      if (now?.media.kind === "youtube") stop();
      else sounding()?.pause();
    },
  };
}

/* ---------- The player ---------- */

const EDGE = 16;
/** How far the pointer goes before a press becomes a drag. */
const SLACK = 5;
const GIZMOS: Partial<Record<MediaKind, string>> = { video: "gzm-video-player", sound: "gzm-sound-player", youtube: "gzm-frame-player" };

export function Player({ stage, main }: { stage: Stage; main: RefObject<HTMLElement | null> }) {
  const { settings, save } = useUI();
  const { now, slot, mini, player, rate } = stage;
  const { corner = "br" } = settings.seen.player ?? {};
  const media = now?.media;
  const el = useRef<HTMLMediaElement>(null);
  const [full, setFull] = useState(false);
  const { state, length } = usePlayback(el, media?.address ?? "", now?.turn ?? 0);
  const drag = useRef<{ x: number; y: number; moved: boolean; picture: boolean }>(undefined);
  const latest = useRef(stage);
  latest.current = stage;
  const loops = !!media && stage.loops.has(media.address);

  useLayoutEffect(() => {
    if (media && media.kind !== "youtube") stage.setState(state);
  }, [state, now?.turn]);
  useLayoutEffect(() => {
    if (el.current) el.current.defaultPlaybackRate = el.current.playbackRate = rate;
  }, [now?.turn, rate]);

  useLayoutEffect(() => {
    const it = player.current;
    const room = main.current;
    if (!it || !room || !media) return;
    const root = document.documentElement;
    const sound = media.kind === "sound";
    let frame = 0;
    const set = () => {
      const box = room.getBoundingClientRect();
      if (mini) {
        const width = Math.min(smallWidth(media.kind, parseFloat(getComputedStyle(root).fontSize) / 16), room.clientWidth - EDGE * 2);
        it.style.width = `${width}px`;
        it.style.height = "";
        it.style.left = `${corner[1] === "l" ? box.left + EDGE : box.left + room.clientWidth - EDGE - width}px`;
        it.style.top = `${corner[0] === "t" ? box.top + EDGE : box.bottom - EDGE - it.offsetHeight}px`;
      } else if (slot) {
        const at = slot.el.getBoundingClientRect();
        it.style.left = `${at.left - box.left + room.scrollLeft}px`;
        it.style.top = `${at.top - box.top + room.scrollTop}px`;
        it.style.width = `${at.width}px`;
        it.style.height = sound ? "" : `${at.height}px`;
        // The row of a sound grows with its name, so its place takes the height from it.
        if (sound) slot.el.style.height = `${it.offsetHeight}px`;
      }
      const below = `${it.offsetHeight + EDGE}px`;
      root.style.setProperty("--aside", mini && corner === "bl" ? below : "0px");
      root.style.setProperty("--below", mini && corner[0] === "b" ? below : "0px");
      settled();
    };
    set();
    const { from, hand } = latest.current;
    if (from.current) fly(it, from.current);
    from.current = undefined;
    if (hand.current) {
      const next = hand.current;
      hand.current = undefined;
      requestAnimationFrame(() => focusOn(it.querySelector<HTMLElement>(`[data-cmp="${next.cmp}"]`), next.seen));
    }
    const watch = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => !growing() && set());
    });
    watch.observe(room);
    if (mini || sound) watch.observe(it);
    if (!mini && slot) {
      watch.observe(slot.el);
      watch.observe(slot.el.closest(".page")!);
    }
    return () => {
      watch.disconnect();
      cancelAnimationFrame(frame);
      root.style.removeProperty("--aside");
      root.style.removeProperty("--below");
    };
  }, [now?.turn, mini, slot, corner, settings.textScale]);

  // Out of sight on its own page, it goes on in the corner as well.
  useEffect(() => {
    if (!slot) return;
    const watch = new IntersectionObserver(([it]) => {
      if (player.current?.matches(".full")) return;
      const { mini, playing, setAway } = latest.current;
      setAway(it.intersectionRatio < 0.3 && (mini || playing()));
    }, { root: main.current, threshold: [0, 0.3] });
    watch.observe(slot.el);
    return () => watch.disconnect();
  }, [slot]);

  useEffect(() => {
    const changed = () => setFull(!!document.fullscreenElement && document.fullscreenElement === player.current);
    document.addEventListener("fullscreenchange", changed);
    return () => document.removeEventListener("fullscreenchange", changed);
  }, []);
  // Where the screen cannot be had, the video fills the window.
  const fill = () => void player.current?.requestFullscreen().catch(() => setFull(true));
  const leave = async () => {
    if (document.fullscreenElement) await document.exitFullscreen();
    setFull(false);
  };
  useEffect(() => {
    if (!full) return;
    const keys = (e: globalThis.KeyboardEvent) => {
      if (e.key !== "Escape" || document.fullscreenElement) return;
      e.preventDefault();
      e.stopPropagation();
      void leave();
    };
    addEventListener("keydown", keys, true);
    return () => removeEventListener("keydown", keys, true);
  }, [full]);
  useEffect(() => void (now || setFull(false)), [now]);
  useEffect(() => void settled(), [full]);

  useEffect(() => {
    const it = el.current;
    const wish = now?.wish;
    if (wish?.full) fill();
    if (!it) return;
    const begin = () => {
      if (wish?.at) it.currentTime = wish.at;
    };
    it.addEventListener("loadedmetadata", begin, { once: true });
    // The browser keeps loading what was taken out of the page until its address is gone.
    return () => {
      it.removeEventListener("loadedmetadata", begin);
      it.pause();
      it.removeAttribute("src");
      it.load();
    };
  }, [now?.turn]);

  const outside = useOutside(media);
  if (!now || !media) return null;
  const name = media.caption || [wordOf(media), now.route.ref?.name].filter(Boolean).join(", ");
  const place = (next: Corner) => {
    stage.from.current = player.current!.getBoundingClientRect();
    if (next !== corner) save({ seen: { ...settings.seen, player: { corner: next } } });
    else {
      player.current!.style.translate = "";
      fly(player.current!, stage.from.current);
      stage.from.current = undefined;
    }
  };
  const close = () => {
    const seen = byKeys();
    const opener = slot?.el.closest<HTMLElement>('[data-ui="media"]');
    stage.stop();
    requestAnimationFrame(() => focusOn(opener?.querySelector<HTMLElement>('[data-cmp="cmp-play"], [data-ui="media-play"]') ?? main.current, seen));
  };
  const play = () => void el.current?.play().catch(() => undefined);
  const acts = {
    toggle: () => (el.current?.paused ? play() : el.current?.pause()),
    seek: (at: number) => {
      if (el.current) el.current.currentTime = at;
    },
    retry: () => {
      el.current?.load();
      play();
      focusOn(player.current?.querySelector<HTMLElement>('[data-cmp="cmp-play"]'), byKeys());
    },
    outside,
  };
  const down = (e: PointerEvent<HTMLElement>) => {
    const target = e.target as Element;
    if (e.button || full || target.closest("button, [role=slider], [role=alert]")) return;
    drag.current = { x: e.clientX, y: e.clientY, moved: false, picture: !!target.closest("video") };
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const move = (e: PointerEvent) => {
    const it = drag.current;
    if (!it || !mini) return;
    const [x, y] = [e.clientX - it.x, e.clientY - it.y];
    if (!it.moved && Math.hypot(x, y) < SLACK) return;
    it.moved = true;
    player.current!.style.translate = `${x}px ${y}px`;
  };
  const drop = (e: PointerEvent) => {
    const it = drag.current;
    drag.current = undefined;
    if (!it) return;
    if (!it.moved) return void (it.picture && e.type === "pointerup" && state !== "blocked" && acts.toggle());
    const at = player.current!.getBoundingClientRect();
    place(e.type === "pointerup" ? nearest(main.current!.getBoundingClientRect(), at.left + at.width / 2, at.top + at.height / 2) : corner);
    player.current!.style.translate = "";
  };
  const tools = mini && (
    <>
      <BarButton id="player-corner" cmp="cmp-corner" icon="corner" label="Next corner" act={() => place(following(corner))} />
      <BarButton id="player-back" cmp="cmp-back" icon="dock" label="Back to the page" act={stage.back} />
      <BarButton id="player-close" cmp="cmp-close" icon="close" label="Close" act={close} />
    </>
  );
  const shared = { ...acts, el, turn: now.turn, state, length, mini, name };
  return (
    <section
      ref={player} className={full ? "player full" : mini ? "player mini" : "player"} data-ui="player" data-name={media.kind} data-corner={mini ? corner : undefined} data-layer={mini || full ? "" : undefined}
      data-gizmo={GIZMOS[media.kind]} data-state={media.kind === "youtube" ? "unverifiable" : state} aria-label={mini ? `Small window, ${name}` : name}
      onKeyDown={(e: KeyboardEvent) => {
        if (e.key !== "Escape" || !mini) return;
        e.preventDefault();
        close();
      }}
      onPointerDown={down} onPointerMove={move} onPointerUp={drop} onPointerCancel={drop}
    >
      {media.kind === "youtube" ? (
        <span className="video-face">
          <span className="screen" data-picture="">
            {/* Only a click on Play makes this frame, so it may begin at once. Nothing makes it again by itself. */}
            <iframe key={now.turn} data-cmp="cmp-picture" src={`${media.address}&autoplay=1`} title={name} referrerPolicy="strict-origin-when-cross-origin" allow="autoplay; encrypted-media; fullscreen; picture-in-picture" sandbox="allow-scripts allow-same-origin allow-presentation" />
          </span>
          <span className="bar" data-icons="">
            <span className="words" data-cmp="cmp-name" data-field="">YouTube</span>
            <BarButton id="media-outside" cmp="cmp-outside" icon="link" label="Open in browser" act={acts.outside} />
            {tools || (
              <>
                <BarButton id="player-small" cmp="cmp-small" icon="small" label="Small window" act={stage.shrink} />
                <BarButton id="player-close" cmp="cmp-close" icon="close" label="Close" act={close} />
              </>
            )}
          </span>
        </span>
      ) : media.kind === "sound" ? (
        <>
          <audio key={now.turn} ref={el as RefObject<HTMLAudioElement>} src={media.address} autoPlay={!now.wish.paused} loop={loops} />
          <SoundFace {...shared} name={mini ? name : nameOf(media)} media={media} loop={loops} setLoop={() => stage.loop(media.address)} corner={tools} />
        </>
      ) : (
        <VideoFace {...shared} rate={rate} speed={() => stage.setRate(nextSpeed(rate))} frames={media.address} full={full} small={() => void leave().then(stage.shrink)} fill={() => (full ? void leave() : fill())} corner={tools}>
          <video key={now.turn} ref={el as RefObject<HTMLVideoElement>} data-cmp="cmp-picture" src={media.address} autoPlay={!now.wish.paused} playsInline aria-label={name} />
        </VideoFace>
      )}
    </section>
  );
}

/* ---------- On the page ---------- */

/** The choice for the open page, until it is left. */
const Once = createContext<{ once: boolean; showHere: () => void }>({ once: false, showHere: () => undefined });
export const OnceProvider = Once.Provider;

/** What the open page holds back, with the two ways to see it. */
export function MediaLine({ texts, then }: { texts: string[]; then?: () => void }) {
  const { settings, save } = useUI();
  const { once, showHere } = useContext(Once);
  const set = mediaSettings(settings.media);
  const line = useRef<HTMLParagraphElement>(null);
  const held = useMemo(() => mediaIn(texts), [texts.join("\n")]).filter((m) => m.kind !== "youtube" && !visible(m.kind, set, once));
  if (!held.length) return null;
  const show = () => {
    const seen = byKeys();
    const room = line.current!.parentElement!;
    showHere();
    then?.();
    // The line goes away, so the first thing that came takes the focus.
    requestAnimationFrame(() => {
      const first = firstControl(room.querySelector<HTMLElement>('[data-ui="media"]:not([data-state="off"], [data-name="youtube"])'));
      focusOn(first ?? room.closest("main"), seen);
      if (seen) first?.scrollIntoView({ block: "nearest" });
    });
  };
  const always = () => {
    save({ media: { ...set, show: true, ...Object.fromEntries(held.map((m) => [FILTERS[m.kind], true])) } });
    show();
  };
  return (
    <p ref={line} className="media-line" data-ui="media-line">
      <span className="muted">{counted(held)}</span>
      <button type="button" className="button" data-ui="media-once" onClick={show}>Show on this page</button>
      <button type="button" className="button quiet" data-ui="media-always" onClick={always}>Always show</button>
    </p>
  );
}

function useOutside(media?: Media) {
  const { toast } = useUI();
  return () => void (media && host.link(media.page).catch((e) => toast({ text: message(e), tone: "bad" })));
}
const OpenOutside = ({ media }: { media: Media }) => <button type="button" className="button quiet" data-ui="media-outside" data-name={media.page} onClick={useOutside(media)}><Icon name="link" />Open in browser</button>;

/** One row in the place of something that is not shown. Built from spans, since it may stand inside a paragraph. */
function Row({ media, state, text, children }: { media: Media; state: string; text?: string; children?: ReactNode }) {
  return (
    <span className="media-row" data-ui="media" data-name={media.kind} data-state={state} role={state === "failed" ? "alert" : undefined}>
      <Icon name={state === "failed" ? "alert" : GLYPHS[media.kind]} />
      <span className="words"><b>{wordOf(media)}</b>{media.caption && !media.beside && `: ${media.caption}`}{text && <small>{text}</small>}</span>
      {children}
    </span>
  );
}

export function MediaItem({ media }: { media: Media }) {
  const { settings } = useUI();
  const { once } = useContext(Once);
  const { now, mini } = useContext(Stages);
  const { route } = useUI();
  const shown = visible(media.kind, mediaSettings(settings.media), once);
  const mine = now?.media.address === media.address && pageOf(now.route) === pageOf(route);
  if (media.kind === "youtube" || mine) return <Film media={media} shown={shown} mine={mine} mini={mini} />;
  if (!shown) return <Row media={media} state="off" />;
  return media.kind === "picture" ? <Picture media={media} /> : media.kind === "animation" ? <Animation media={media} /> : <Film media={media} shown mine={false} mini={mini} />;
}

/** True from the moment something comes near the part of the page that is on screen. */
function useNear(box: RefObject<HTMLElement | null>): boolean {
  const [near, setNear] = useState(false);
  useEffect(() => {
    if (near || !box.current) return;
    const watch = new IntersectionObserver((seen) => seen.some((it) => it.isIntersecting) && setNear(true), { root: box.current.closest("main"), rootMargin: "600px 0px" });
    watch.observe(box.current);
    return () => watch.disconnect();
  }, [near]);
  return near;
}

/** Whether something loaded, with a limit to the waiting. */
function useLoading(begun: boolean) {
  const [turn, setTurn] = useState(0);
  const [state, setState] = useState<"wait" | "ready" | "failed">("wait");
  useEffect(() => {
    if (!begun || state !== "wait") return;
    const timer = setTimeout(() => setState("failed"), PATIENCE);
    return () => clearTimeout(timer);
  }, [begun, state, turn]);
  return {
    turn, state,
    ready: () => setState("ready"),
    fail: () => setState("failed"),
    again: () => {
      setState("wait");
      setTurn((n) => n + 1);
    },
  };
}

const Failed = ({ media, again }: { media: Media; again: () => void }) => (
  <Row media={media} state="failed" text="Could not load">
    <button type="button" className="button" data-ui="media-retry" onClick={(e) => { handOver(e.currentTarget.parentElement!); again(); }}>Try again</button>
    <OpenOutside media={media} />
  </Row>
);

/** Sizes that were seen, so that a picture has its place before it loads again. */
const sizes = new Map<string, [number, number]>();

/** The place of a picture. What is on screen keeps its height, so the text around it stays where it is. */
function useFrame(media: Media, box: RefObject<HTMLElement | null>) {
  const [size, setSize] = useState(sizes.get(media.address));
  return {
    style: size ? { width: size[0], aspectRatio: `${size[0]} / ${size[1]}` } : undefined,
    measured: (img: HTMLImageElement) => {
      if (!img.naturalWidth || !img.naturalHeight) return;
      const next: [number, number] = [img.naturalWidth, img.naturalHeight];
      sizes.set(media.address, next);
      const at = box.current!.getBoundingClientRect();
      const room = box.current!.closest("main")?.getBoundingClientRect();
      if (!room || at.top > room.bottom || at.bottom < room.top) setSize(next);
    },
  };
}

function Picture({ media }: { media: Media }) {
  const { enlarge } = useContext(Stages);
  const box = useRef<HTMLButtonElement>(null);
  const near = useNear(box);
  const load = useLoading(near);
  const frame = useFrame(media, box);
  if (load.state === "failed") return <Failed media={media} again={load.again} />;
  return (
    <span className="media" data-ui="media" data-name={media.kind} data-state={load.state}>
      <button ref={box} type="button" className="frame" style={frame.style} data-ui="media-open" data-name={media.address} data-caption={media.caption} aria-label={`Enlarge: ${nameOf(media)}`} aria-busy={load.state === "wait"} aria-disabled={load.state === "wait" || undefined} onClick={(e) => load.state === "ready" && enlarge(media, e.currentTarget)}>
        {near && <img key={load.turn} src={media.address} alt={nameOf(media)} referrerPolicy="no-referrer" decoding="async" draggable={false} onLoad={(e) => { frame.measured(e.currentTarget); load.ready(); }} onError={load.fail} />}
      </button>
      {media.caption && !media.beside && <span className="caption">{media.caption}</span>}
    </span>
  );
}

/** Its first picture until somebody plays it. */
function Animation({ media }: { media: Media }) {
  const box = useRef<HTMLSpanElement>(null);
  const still = useRef<HTMLCanvasElement>(null);
  const near = useNear(box);
  const load = useLoading(near);
  const frame = useFrame(media, box);
  const [moves, setMoves] = useState(false);
  if (load.state === "failed") return <Failed media={media} again={load.again} />;
  const loaded = (img: HTMLImageElement) => {
    const { current: el } = still;
    if (el) {
      el.width = img.naturalWidth;
      el.height = img.naturalHeight;
      el.getContext("2d")?.drawImage(img, 0, 0);
    }
    frame.measured(img);
    load.ready();
  };
  return (
    <span className="media" data-ui="media" data-name={media.kind} data-state={moves ? "playing" : load.state}>
      <span ref={box} className="frame" style={frame.style}>
        <canvas ref={still} hidden={moves || load.state !== "ready"} role="img" aria-label={nameOf(media)} />
        {near && (moves || load.state === "wait") && <img key={load.turn} className={moves ? undefined : "unseen"} src={media.address} alt={nameOf(media)} referrerPolicy="no-referrer" draggable={false} onLoad={(e) => load.state === "wait" && loaded(e.currentTarget)} onError={load.fail} />}
      </span>
      <span className="caption">
        <button type="button" className="button" data-ui={moves ? "media-stop" : "media-play"} aria-disabled={load.state === "wait" || undefined} onClick={() => load.state === "ready" && setMoves(!moves)}><Icon name={moves ? "stop" : "play"} />{moves ? "Stop" : "Play"}</button>
        {!media.beside && media.caption}
      </span>
    </span>
  );
}

/** What plays with a sound. A video shows a still until it is started, a sound its row and YouTube a line of text. */
function Film({ media, shown, mine, mini }: { media: Media; shown: boolean; mine: boolean; mini: boolean }) {
  const stage = useContext(Stages);
  const { start, claim, release, slot, rate } = stage;
  const id = useId();
  const box = useRef<HTMLSpanElement>(null);
  const near = useNear(box);
  const [turn, setTurn] = useState(0);
  const [failed, setFailed] = useState(false);
  const [length, setLength] = useState(lengths.get(media.address) ?? 0);
  const outside = useOutside(media);
  const tube = media.kind === "youtube";
  const here = mine && (!slot || slot.id === id);
  useLayoutEffect(() => {
    if (here && box.current) claim({ id, el: box.current });
  }, [here]);
  useLayoutEffect(() => () => release(id), [here]);
  // The player learned the length in the meantime.
  useEffect(() => setLength(lengths.get(media.address) ?? 0), [here]);

  if (here)
    return (
      <span className="media film" data-ui="media" data-name={media.kind} data-state={stage.state === "blocked" ? "failed" : "playing"}>
        <span ref={box} className={`stage ${media.kind}${mini ? " out" : ""}`}>
          {mini && <span className="muted">Playing in the small window</span>}
          {mini && <button type="button" className="button" data-ui="player-return" onClick={stage.back}>Bring it back</button>}
        </span>
        {media.caption && !media.beside && media.kind !== "sound" && <span className="caption">{media.caption}</span>}
      </span>
    );
  if (tube)
    return (
      <Row media={media} state="ready" text={shown ? undefined : "Plays from YouTube, so Google can see your IP address."}>
        <button type="button" className="button" data-ui="media-play" onClick={() => start(media, { focus: "cmp-small" })}><Icon name="play" />{shown ? "Play" : "Play here"}</button>
        <OpenOutside media={media} />
      </Row>
    );
  const acts = {
    toggle: () => start(media, { focus: "cmp-play" }),
    retry: () => {
      setFailed(false);
      setTurn(turn + 1);
    },
    outside,
  };
  if (media.kind === "sound")
    return (
      <span className="media film" data-ui="media" data-name="sound" data-state="ready">
        <span className="still" data-gizmo="gzm-sound-player" data-state="idle"><SoundFace {...acts} seek={(at) => start(media, { at, focus: "cmp-shape" })} media={media} name={nameOf(media)} state="idle" length={length} loop={stage.loops.has(media.address)} setLoop={() => stage.loop(media.address)} /></span>
      </span>
    );
  return (
    <span className="media film" data-ui="media" data-name="video" data-state={failed ? "failed" : length ? "ready" : "wait"}>
      <span ref={box} className="still" data-gizmo="gzm-video-player" data-state={failed ? "blocked" : "idle"}>
        <VideoFace {...acts} seek={(at) => start(media, { at, paused: true, focus: "cmp-timeline" })} name={nameOf(media)} state={failed ? "blocked" : "idle"} length={length} rate={rate} speed={() => stage.setRate(nextSpeed(rate))} frames={media.address} small={() => start(media, { small: true, focus: "cmp-back" })} fill={() => start(media, { full: true, focus: "cmp-full" })}>
          {near && (
            <video
              key={turn} data-cmp="cmp-picture" src={media.address} preload="metadata" muted playsInline tabIndex={-1} aria-hidden="true" onClick={acts.toggle} onError={() => setFailed(true)}
              onLoadedMetadata={(e) => {
                if (!Number.isFinite(e.currentTarget.duration)) return;
                lengths.set(media.address, e.currentTarget.duration);
                setLength(e.currentTarget.duration);
              }}
            />
          )}
        </VideoFace>
      </span>
      {media.caption && !media.beside && <span className="caption">{media.caption}</span>}
    </span>
  );
}

/* ---------- Large view ---------- */

const PAN = 60;

export function LargePicture({ list, first, close }: { list: Media[]; first: number; close: () => void }) {
  const [at, setAt] = useState(first);
  const [pan, setPan] = useState<[x: number, y: number]>();
  const [failed, setFailed] = useState(false);
  const [turn, setTurn] = useState(0);
  const img = useRef<HTMLImageElement>(null);
  const drag = useRef<{ x: number; y: number; from?: [number, number]; moved: boolean }>(undefined);
  const media = list[at];
  const outside = useOutside(media);
  const many = list.length > 1;
  const show = (next: number) => {
    setAt((next + list.length) % list.length);
    setPan(undefined);
    setFailed(false);
  };
  /** At least twice as large, and never less than the real size. */
  const scale = () => Math.max(2, (img.current?.naturalWidth ?? 0) / (img.current?.clientWidth || 1));
  const moved = (x: number, y: number): [number, number] => {
    const { clientWidth: w, clientHeight: h, parentElement: room } = img.current!;
    const [free, high] = [Math.max(0, (w * scale() - room!.clientWidth) / 2), Math.max(0, (h * scale() - room!.clientHeight) / 2)];
    return [Math.max(-free, Math.min(free, x)), Math.max(-high, Math.min(high, y))];
  };
  const zoom = () => !failed && setPan(pan ? undefined : [0, 0]);
  const keys = (e: KeyboardEvent) => {
    const step = ({ ArrowLeft: [1, 0], ArrowRight: [-1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] } as Record<string, [number, number]>)[e.key];
    if (!step) return;
    e.preventDefault();
    if (pan) setPan(moved(pan[0] + step[0] * PAN, pan[1] + step[1] * PAN));
    else if (many && step[0]) show(at - step[0]);
  };
  return (
    <div className="view-body" onKeyDown={keys}>
      <div
        className={pan ? "sheet zoomed" : "sheet"} data-picture=""
        onPointerDown={(e) => {
          if (e.button || (e.target as Element).closest("[role=alert]")) return;
          drag.current = { x: e.clientX, y: e.clientY, from: pan, moved: false };
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          const it = drag.current;
          if (!it) return;
          const [x, y] = [e.clientX - it.x, e.clientY - it.y];
          if (Math.hypot(x, y) >= SLACK) it.moved = true;
          if (it.from && it.moved) setPan(moved(it.from[0] + x, it.from[1] + y));
        }}
        onPointerUp={() => {
          if (drag.current && !drag.current.moved) zoom();
          drag.current = undefined;
        }}
        onPointerCancel={() => (drag.current = undefined)}
      >
        {failed ? (
          <Notice text="This picture can't be shown right now" retry={() => { setFailed(false); setTurn(turn + 1); }} outside={outside} />
        ) : (
          <img key={`${at} ${turn}`} ref={img} data-cmp="cmp-picture" src={media.address} alt={nameOf(media)} referrerPolicy="no-referrer" draggable={false} data-still={drag.current?.moved || undefined} style={pan && { transform: `translate(${pan[0]}px, ${pan[1]}px) scale(${scale()})` }} onError={() => setFailed(true)} />
        )}
      </div>
      <div className="bar" data-icons="">
        <p className="words" data-cmp="cmp-caption" data-field="">{nameOf(media)}</p>
        {many && <span className="time" data-cmp="cmp-count" data-field="" role="status">{at + 1} of {list.length}</span>}
        {many && <BarButton id="picture-previous" cmp="cmp-previous" icon="previous" label="Previous picture" act={() => show(at - 1)} />}
        {many && <BarButton id="picture-next" cmp="cmp-next" icon="next" label="Next picture" act={() => show(at + 1)} />}
        <BarButton id="picture-zoom" cmp="cmp-zoom" icon="zoom" label={pan ? "Fit" : "Zoom in"} on={!!pan} disabled={failed} act={zoom} />
        {!failed && <BarButton id="media-outside" cmp="cmp-outside" icon="link" label="Open in browser" act={outside} />}
        <BarButton id="picture-close" cmp="cmp-close" icon="close" label="Close" act={close} />
      </div>
    </div>
  );
}

/** The pictures the open page can enlarge, in their order. */
export const picturesOf = (page: HTMLElement) => [...page.querySelectorAll<HTMLElement>('[data-ui="media-open"]')].flatMap((el) => mediaOf(el.dataset.name!, el.dataset.caption) ?? []);
