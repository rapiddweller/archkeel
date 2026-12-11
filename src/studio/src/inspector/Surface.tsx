import { useState } from "react";
import type { StudioItem } from "../model/studio-model.js";
import { KIND_NOTE, PAGE_SIZE, surface, surfaceCount } from "./view-model.js";

export function Surface({ item }: { item: StudioItem }) {
  const [query, setQuery] = useState("");
  const [limit, setLimit] = useState(PAGE_SIZE);
  const result = surface(item, query, limit);
  if (item.public_names === undefined && item.public === undefined) return <details><summary>Declared public surface</summary><p>Unknown: Public names are not published.</p></details>;
  return <details open><summary>Declared public surface ({result.total})</summary>
    <label>Search exported symbols <input aria-label="Search exported symbols" value={query} onChange={event => {
      setQuery(event.target.value); setLimit(PAGE_SIZE);
    }} /></label>
    <p className="inspector-muted">{KIND_NOTE}</p>
    <p>{surfaceCount(result.matches, result.total)}</p>
    {result.matches === 0 ? <p>No match</p> : <ul>{result.items.map(name => <li key={name.identity}>
      <span title={name.identity !== name.display_name ? name.identity : undefined}>{name.display_name}</span>
    </li>)}</ul>}
    {result.items.length < result.matches && <button onClick={() => setLimit(limit + PAGE_SIZE)}>Show more</button>}
  </details>;
}

export function Planned({ names }: { names: string[] }) {
  const [limit, setLimit] = useState(PAGE_SIZE);
  return <details><summary>Planned public surface ({names.length})</summary>
    <ul>{names.slice(0, limit).map((name, index) => <li key={`${name}:${index}`}>{name}</li>)}</ul>
    {limit < names.length && <button onClick={() => setLimit(limit + PAGE_SIZE)}>Show more</button>}
  </details>;
}
