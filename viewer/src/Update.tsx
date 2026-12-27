import { parts, type Part } from "./api";
import { locale } from "./language/locale";
import { brief, fraction, shortVersion, stamp } from "./logic";
import type { Store } from "./store";
import type { Look } from "./icons/pick";
import { Button, type Glyph, Icon, LookIcon } from "./ui";

type Mark = "waiting" | "working" | "good" | "bad" | "idle";
const marks: Partial<Record<Mark, Glyph>> = { working: "update", good: "check", bad: "alert" };
const subjects: Record<Part, Look> = { api: "part plain", docs: "book plain", releases: "sparkles plain" };

/** The three parts of the documentation, each with where it stands. */
export function Parts({ store: { job, status } }: { store: Store }) {
  const have: Record<Part, string> = {
    api: status?.engineVersion ? `Engine ${shortVersion(status.engineVersion)}` : "",
    docs: status?.docsDate && !Number.isNaN(Date.parse(status.docsDate)) ? new Date(status.docsDate).toLocaleDateString(locale.now, { dateStyle: "medium" }) : status?.docsCommit ? status.docsCommit.slice(0, 7) : "",
    releases: status?.latestRelease ? `Release ${status.latestRelease}` : "",
  };
  return (
    <ul className="parts">
      {(Object.keys(parts) as Part[]).map((id) => {
        const step = job.steps[id];
        const result = job.report?.parts.find((p) => p.id === id);
        const working = job.busy && !!step && !["done", "skipped", "failed"].includes(step.step);
        const mark: Mark = result?.state === "failed" || step?.step === "failed" ? "bad" : working ? "working" : result || step?.step === "done" || step?.step === "skipped" ? "good" : job.busy && !job.undoing ? "waiting" : have[id] ? "good" : "idle";
        const done = fraction(step);
        const text = working ? step.text : (result?.message ?? (step?.step === "failed" ? step.text : have[id] || (job.busy ? "Next" : "Not here yet")));
        return (
          <li key={id} data-ui={`part-${id}`} data-state={mark}>
            <LookIcon look={subjects[id]} />
            <div>
              <b>{parts[id]}</b>
              <span>{text}</span>
              {working && <progress aria-label={parts[id]} {...(done === null ? {} : { value: done, max: 1 })} />}
            </div>
            {marks[mark] && <Icon name={marks[mark]} className={mark === "working" ? "spin" : undefined} />}
          </li>
        );
      })}
    </ul>
  );
}

export function UpdatePanel({ store, close }: { store: Store; close: () => void }) {
  const { job, status, run, stop } = store;
  const checked = status?.lastCheck?.at;
  const failed = job.report?.parts.some((p) => p.state === "failed");
  return (
    <>
      <h2 data-cmp="cmp-title">Update</h2>
      <div data-cmp="cmp-text"><Parts store={store} /></div>
      {job.error && !failed && <p className="flag"><Icon name="alert" /><span>{job.error}</span></p>}
      <p className="muted" role="status" data-ui="progress">{job.busy ? (job.stopping ? "Stopping" : job.undoing ? "Undoing the update" : job.older ? "Getting older release notes. This can take a few minutes." : "You can go on reading") : job.stopped ? "Stopped. What you had is still here." : checked ? `Checked ${stamp(checked)}` : ""}</p>
      <div className="dialog-foot">
        <button type="button" className="button" data-ui="update-close" data-cmp="cmp-safe" onClick={close}>Close</button>
        {job.busy
          ? !job.undoing && <Button className="button" data-ui="update-stop" data-cmp="cmp-act" disabled={job.stopping} onClick={() => void stop()}>Stop</Button>
          : <Button className="button primary" data-ui="update-run" data-cmp="cmp-act" onClick={() => void run(true)}>{job.stopped ? "Go on" : job.error ? "Try again" : "Update now"}</Button>}
      </div>
    </>
  );
}

/** Stands in place of every page until the first classes are there. */
export function FirstStart({ store }: { store: Store }) {
  const { job, run, stop, status } = store;
  return (
    <section className="first" data-ui="first-start" aria-label="First start">
      <h1>{job.busy ? "Getting the Roblox documentation" : "The Roblox documentation is not here yet"}</h1>
      <Parts store={store} />
      {job.error && <p className="flag" role="alert"><Icon name="alert" /><span>{job.error}</span></p>}
      <div className="actions">
        {job.busy
          ? <><Button className="button" data-ui="update-stop" disabled={job.stopping} onClick={() => void stop()}>{job.stopping ? "Stopping" : "Stop"}</Button><span className="muted">Search opens after the first part.</span></>
          : <><Button className="button primary" data-ui="update-run" onClick={() => void run(true)}>{job.stopped ? "Go on" : job.error ? "Try again" : "Get it"}</Button></>}
      </div>
      <p className="hidden-title" role="status">{status && !job.busy ? brief(status) : ""}</p>
    </section>
  );
}
