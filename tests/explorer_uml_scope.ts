import { readFileSync } from "node:fs";

// The tests run with the repository root as the working directory.
const published = JSON.parse(readFileSync("tests/explorer-uml-published.json", "utf8"));
const items = new Map(published.items.map(item => [item.id, item]));

export function fixtureScope(view: string, name: string) {
  const owner = items.get(`component:${name}`);
  const members = view === "interface" ? [owner] : published.items.filter(item => item.parent === owner.id);
  const inside = new Set(members.map(item => item.id));
  const edges = published.edges.filter(({ source, target }) => {
    if (view === "system") return inside.has(source) && inside.has(target);
    if (view === "interface") return target === owner.id;
    return source !== owner.id && target !== owner.id && (inside.has(source) || inside.has(target));
  });
  const dependencies = edges.map(edge => ({
    edge, source: items.get(edge.source), target: items.get(edge.target),
    through: edge.through ?? [], rationale: edge.rationale ?? null,
  }));
  const outside = new Set(edges.flatMap(({ source, target }) => [source, target]).filter(id => !inside.has(id)));
  return {
    view, owner, members, dependencies,
    context: Array.from(outside, id => items.get(id)),
    provider: view === "interface" ? owner : null,
    contracts: new Map(published.overviews.map(record => [
      `component:${record.contract_node.id}`, { path: record.contract_path, node: record.contract_node },
    ])),
  };
}
