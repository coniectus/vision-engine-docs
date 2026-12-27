import { useEffect, useRef, useState } from "react";
import { call, desktop, host, message, type Part, type Progress, type Report, type Settings, type Status } from "./api";
import { say } from "./language/interface";
import { brief, dailyDelay, shortVersion, shouldStart } from "./logic";

export interface Toast {
  text: string;
  tone?: "good" | "bad" | "wait";
  label?: string;
  act?: () => void;
}

export interface Job {
  busy: boolean;
  undoing?: boolean;
  stopping?: boolean;
  stopped?: boolean;
  error?: string;
  report?: Report;
  latest?: Progress;
  /** The hundreds of older notes are on their way. */
  older?: boolean;
  steps: Partial<Record<Part | "finish", Progress>>;
}

const idle: Job = { busy: false, steps: {} };
export type Store = ReturnType<typeof useStore>;

/** The status, the settings and the one update that can run. Everything else reads from here. */
export function useStore(toast: (t: Toast) => void, openNews: () => void, agreed: (s: Settings) => boolean) {
  const [status, setStatus] = useState<Status>();
  const [settings, setSettings] = useState<Settings>();
  const [error, setError] = useState("");
  const [job, setJob] = useState<Job>(idle);
  const [revision, setRevision] = useState(0);
  const [hidden, setHidden] = useState(false);
  const saved = useRef<Settings>(undefined);
  const writes = useRef(Promise.resolve());
  const active = useRef(false);
  const stopAsked = useRef(false);
  const lastRun = useRef(0);
  const seen = useRef("");

  function save(changes: Partial<Settings>) {
    if (!saved.current) return;
    saved.current = { ...saved.current, ...changes };
    setSettings(saved.current);
    writes.current = writes.current.then(() =>
      call("settings.set", { changes }).then(
        () => undefined,
        (e) => toast({ text: message(e), tone: "bad", label: "Try again", act: () => save(changes) }),
      ),
    );
  }

  /** A new revision makes every open page read again, so it only moves when the documentation did. */
  function take(next: Status) {
    const key = JSON.stringify([next.ready, next.engineVersion, next.docsCommit, next.latestRelease, next.updatedAt, next.counts]);
    setStatus(next);
    if (key !== seen.current) {
      seen.current = key;
      setRevision((n) => n + 1);
    }
  }
  const refresh = async () => {
    const next = await call("status", {});
    take(next);
    return next;
  };

  /** The start that waited for the terms. */
  function begin() {
    if (status && saved.current && shouldStart(status, saved.current)) void run(false);
  }

  async function load() {
    setError("");
    try {
      const [preferences, state] = await Promise.all([call("settings.get", {}), call("status", {})]);
      saved.current = preferences;
      setSettings(preferences);
      take(state);
      // Nothing connects before the reader agreed.
      if (agreed(preferences) && shouldStart(state, preferences)) void run(false);
    } catch (e) {
      setError(message(e));
    }
  }
  useEffect(() => void load(), []);

  function notify(text: string, target: "news" | "panel") {
    if (desktop) host.notify(say(text), target).catch(() => undefined);
  }

  function failed(text: string, manual: boolean) {
    setJob((j) => ({ ...j, busy: false, stopping: false, error: text }));
    if (!manual) return;
    toast({ text, tone: "bad", label: "Try again", act: () => void run(true) });
    notify(text, "panel");
  }

  async function run(manual: boolean) {
    if (active.current) return;
    active.current = true;
    stopAsked.current = false;
    lastRun.current = Date.now() / 1000;
    setJob({ busy: true, steps: {} });
    try {
      let told = false;
      const report = await call("update.run", {}, (p) => {
        if (p.older && !told) {
          told = true;
          toast({ text: "Getting older release notes. This can take a few minutes.", tone: "wait" });
        }
        setJob((j) => ({ ...j, latest: p, older: j.older || p.older, steps: { ...j.steps, [p.part]: p } }));
        if (p.step === "done") void refresh().catch(() => undefined);
      });
      const next = await refresh();
      if (stopAsked.current && !report.ok) setJob((j) => ({ ...j, report, busy: false, stopping: false, stopped: true }));
      else if (!report.ok) {
        setJob((j) => ({ ...j, report }));
        failed(report.parts.find((p) => p.state === "failed")?.message ?? "Some parts could not be updated. Try again later.", manual);
      } else {
        setJob((j) => ({ ...j, report, busy: false, stopping: false }));
        if (report.changed && report.parts.some((p) => p.state === "updated")) {
          const text = resultText(report, next);
          toast({ text: text.split(":")[0], tone: "good", label: "See what changed", act: openNews });
          notify(text, "news");
        } else if (manual) toast({ text: "Everything is up to date", tone: "good" });
      }
    } catch (e) {
      if (stopAsked.current || (e as { code?: string })?.code === "cancelled") setJob((j) => ({ ...j, busy: false, stopping: false, stopped: true }));
      else failed(message(e), manual);
      await refresh().catch(() => undefined);
    } finally {
      active.current = false;
    }
  }

  async function stop() {
    stopAsked.current = true;
    setJob((j) => ({ ...j, stopping: true }));
    try {
      const { cancelled } = await call("update.cancel", {});
      if (!cancelled) setJob((j) => ({ ...j, stopping: false }));
    } catch (e) {
      stopAsked.current = false;
      setJob((j) => ({ ...j, stopping: false }));
      toast({ text: message(e), tone: "bad", label: "Try again", act: () => void stop() });
    }
  }

  async function undo(id: string) {
    if (active.current) return;
    active.current = true;
    setJob({ busy: true, undoing: true, steps: {} });
    try {
      take(await call("update.undo", { id }));
      setJob(idle);
      toast({ text: "Update undone", tone: "good" });
    } catch (e) {
      setJob(idle);
      toast({ text: message(e), tone: "bad", label: "Try again", act: () => void undo(id) });
    } finally {
      active.current = false;
    }
  }

  const line = lineOf(job, status);

  useEffect(() => {
    if (!desktop || !status) return;
    const text = job.busy ? line : [status.engineVersion && `Engine ${shortVersion(status.engineVersion)}`, line && line[0].toLowerCase() + line.slice(1)].filter(Boolean).join(", ");
    const timer = setTimeout(() => host.report(say(text) || brief(status), job.busy).catch(() => undefined), 150);
    return () => clearTimeout(timer);
  }, [job.busy, line, status]);

  useEffect(() => {
    if (!hidden || !settings?.dailyInTray || !status || job.busy) return;
    const timer = setTimeout(() => void run(false), dailyDelay(Math.max(status.lastCheck?.at ?? 0, lastRun.current)));
    return () => clearTimeout(timer);
  }, [hidden, settings?.dailyInTray, status, job.busy]);

  return { settings, status, save, begin, error, load, revision, undo, run, stop, job, line, setHidden };
}

function resultText(report: Report, status: Status): string {
  const api = report.parts.find((p) => p.id === "api" && p.state === "updated");
  if (api && status.engineVersion) {
    const counts = [api.added && `${api.added.toLocaleString()} added`, api.changed && `${api.changed.toLocaleString()} changed`].filter(Boolean).join(", ");
    return `Updated to engine ${shortVersion(status.engineVersion)}${counts ? `: ${counts}` : ""}`;
  }
  const releases = report.parts.find((p) => p.id === "releases" && p.state === "updated");
  if (releases && status.latestRelease) return `Release notes up to ${status.latestRelease} are here`;
  return "The documentation was updated";
}

function lineOf(job: Job, status?: Status): string {
  if (job.undoing) return "Undoing the update";
  if (job.stopping) return "Stopping";
  if (job.busy) return job.latest?.text || "Looking for changes";
  if (job.stopped) return "Update stopped";
  if (job.error) return job.error;
  switch (status?.lastCheck?.state) {
    case "unknown":
      return status.lastCheck.message || "Could not look for updates";
    case "behind":
      return status.lastCheck.message || "An update is ready";
    case "current":
      return "Up to date";
    default:
      return "";
  }
}
