import { useEffect, useState, type FormEvent } from "react";
import { fetchSearch, type Page } from "../api/studio-api.js";
import type { StudioItem } from "../model/studio-model.js";
import { canOpenScope } from "../workspace/workspace-state.js";

type SearchRequest = { text: string; cursor?: string; previous: readonly (string | undefined)[] };

export function Search({ parent, snapshot, hideTests, onOpen, onSelect }: {
  hideTests: boolean;
  parent?: string; snapshot?: string;
  onOpen(item: StudioItem): void;
  onSelect(item: StudioItem): void;
}) {
  const [disclosureOpen, setDisclosureOpen] = useState(false);
  function choose(action: (item: StudioItem) => void, item: StudioItem) {
    search(null);
    setDisclosureOpen(false);
    action(item);
  }
  const [wholeSnapshot, setWholeSnapshot] = useState(false);
  const [request, setRequest] = useState<SearchRequest | null>(null);
  const [page, setPage] = useState<Page<StudioItem> | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!request) return;
    let active = true;
    void fetchSearch({ text: request.text, hide_tests: hideTests ? 1 : undefined, cursor: request.cursor, parent: wholeSnapshot ? undefined : parent, limit: 12 }, snapshot).then(
      page => { if (active) setPage(page); },
      (error: unknown) => {
        if (active) setError(error instanceof Error ? error.message : "The search failed.");
      },
    );
    return () => { active = false; };
  }, [request, parent, snapshot, wholeSnapshot, hideTests]);

  function search(next: SearchRequest | null) {
    setError(null);
    setPage(null);
    setRequest(next);
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const input = new FormData(event.currentTarget).get("search");
    if (typeof input === "string" && input.trim()) search({ text: input.trim(), previous: [] });
  }

  return <details className="studio-structure-search" open={disclosureOpen}>
    <summary onClick={event => {
      event.preventDefault();
      setDisclosureOpen(open => !open);
    }}>Search</summary>
    <section className="studio-search" aria-label="Search">
    {parent && <label>Search in <select value={wholeSnapshot ? "snapshot" : "scope"}
      onChange={event => { setWholeSnapshot(event.currentTarget.value === "snapshot"); if (request) search({ text: request.text, previous: [] }); }}>
      <option value="scope">This scope</option><option value="snapshot">Entire snapshot</option>
    </select></label>}
    <form id="search-form" onSubmit={submit}>
      <input id="search" name="search" aria-label="Search structure" placeholder="Name, path or language"
        type="search" required maxLength={180} onChange={event => {
          if (!event.currentTarget.value) search(null);
        }} />
      <button>Search</button>
    </form>
    {request ? <section className="studio-search-results" aria-label="Search results">
      <button type="button" onClick={() => search(null)}>Close search results</button>
      {error ? <p role="alert">{error} <button type="button" onClick={() => search({ ...request })}>Retry</button></p>
        : page === null ? <p role="status">Searching…</p>
        : page.items.length === 0 ? <p role="status">No results.</p>
        : <ul>{page.items.map(item => {
          // The button shows the short name. The identity after it tells equal short names apart.
          const name = item.display_name ?? item.name;
          return <li key={item.id} data-result-id={item.id}>
            <button type="button" onClick={() => choose(onSelect, item)}>{name}</button>
            <small>{item.class_kind ?? item.kind}{item.kind === "module" && item.language && ` · ${item.language}`}
              {item.part && ` · part ${item.part}`}{item.path && ` · ${item.path}`}{name !== item.name && ` · ${item.name}`}</small>
            {canOpenScope(item) ? <button type="button" aria-label={`Open ${name}`}
              onClick={() => choose(onOpen, item)}>Open</button> : null}
          </li>;
        })}</ul>}
      {request.previous.length ? <button type="button" onClick={() => search({
        text: request.text, cursor: request.previous.at(-1), previous: request.previous.slice(0, -1),
      })}>Previous results</button> : null}
      {page?.next_cursor ? <button type="button" onClick={() => {
        if (page.next_cursor) search({
          text: request.text, cursor: page.next_cursor, previous: [...request.previous, request.cursor],
        });
      }}>More results</button> : null}
    </section> : null}
  </section></details>;
}
