import { Words } from "./language/Words";
import { amount, title } from "./logic";
import { Button, Code, useData, useUI, Waiting } from "./ui";

const MORE = 30;

/** Every script of the documentation, found by its title, its page or its code. */
export function ExampleList() {
  const { route, patch, open } = useUI();
  const q = (route.filter ?? "").trim();
  const limit = route.examples || MORE;
  const read = useData("examples", { q, limit }, { delay: 80, keep: true });
  const found = read.data;
  if (!found) return <Waiting of={read} rows={8} />;
  if (!found.total) return <p className="empty" data-ui="examples-none">{q ? <>No example with “{q}”.</> : "No examples yet. They come with the next update."}</p>;
  return (
    <>
      <p className="muted small" role="status">{amount(found.total, "example")} from the documentation of Roblox, under the MIT license.</p>
      <ul className="example-list" data-ui="examples">
        {found.items.map((it) => (
          <li key={it.code}>
            <Code text={it.code} title={it.title || "Example"} />
            <p className="muted small">From <button type="button" className="link" data-ui="doc-link" data-ref={JSON.stringify(it.from)} onClick={() => open(it.from)}><Words text={title(it.from)} /></button></p>
          </li>
        ))}
      </ul>
      {found.total > found.items.length && <Button className="button quiet show-all" data-ui="examples-more" onClick={() => patch({ examples: limit + MORE })}>Show {Math.min(MORE, found.total - found.items.length)} more</Button>}
    </>
  );
}
