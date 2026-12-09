import type { ReactNode } from "react";
import type { StudioItem } from "../../model/studio-model.js";
import { itemName } from "./view-model.js";
import type { ComponentRef, DependencyLink, InterfaceRef } from "./view-model.js";

export const NO_OPERATION_LIST = "No operation list published";

export function Section({ title, children }: { title: string; children: ReactNode }) {
  return <section className="di-section">
    <h3 className="di-label">{title}</h3>
    {children}
  </section>;
}

export function Muted({ children }: { children: ReactNode }) {
  return <p className="di-muted">{children}</p>;
}

export function Chips({ names, label }: { names: readonly string[]; label: string }) {
  return <ul className="di-chips" aria-label={label}>
    {names.map(name => <li key={name} className="di-chip">{name}</li>)}
  </ul>;
}

export function TextList({ lines }: { lines: readonly string[] }) {
  if (lines.length === 1) return <p className="di-text">{lines[0]}</p>;
  return <ul className="di-text-list">{lines.map(line => <li key={line}>{line}</li>)}</ul>;
}

export function ItemButton({ item, onSelect }: { item: StudioItem; onSelect(id: string): void }) {
  return <button type="button" className="di-link" onClick={() => onSelect(item.id)}>{itemName(item)}</button>;
}

export function Through({ names, label }: { names: readonly string[]; label: string }) {
  return names.length ? <Chips names={names} label={label} /> : <span className="di-muted">{NO_OPERATION_LIST}</span>;
}

// Providers and consumers share one row: the component, what it uses, and the published rationale.
export function LinkRows({ links, onSelect, empty }: {
  links: readonly DependencyLink[];
  onSelect(id: string): void;
  empty: string;
}) {
  if (links.length === 0) return <Muted>{empty}</Muted>;
  return <ul className="di-rows">
    {links.map(link => {
      const types = link.dependency.typeBindings?.length ?? 0;
      return <li key={link.dependency.edge.id} className="di-row">
        <ItemButton item={link.item} onSelect={onSelect} />
        <Through names={link.through} label={`Granted operations for ${itemName(link.item)}`} />
        {types > 0 ? <small className="di-note">{types} auto-granted {types === 1 ? "type binding" : "type bindings"}</small> : null}
        {link.rationale ? <small className="di-note">{link.rationale}</small> : null}
      </li>;
    })}
  </ul>;
}

// A component named by id. It opens only when the scope holds the item.
export function ComponentButton({ component, onSelect }: { component: ComponentRef; onSelect(id: string): void }) {
  return component.item ? <ItemButton item={component.item} onSelect={onSelect} /> :
    <span className="di-mono">{component.name}</span>;
}

export function InterfaceRows({ rows, onSelectInterface }: {
  rows: readonly InterfaceRef[];
  onSelectInterface?(id: string | null): void;
}) {
  return <ul className="di-rows">
    {rows.map(row => <li key={row.id} className="di-row">
      {onSelectInterface ?
        <button type="button" className="di-link" onClick={() => onSelectInterface(row.id)}>{row.name}</button> :
        <span>{row.name}</span>}
      <span className="di-note">{row.operationCount === 1 ? "1 operation" : `${row.operationCount} operations`}</span>
      {row.used.length ? <Chips names={row.used} label={`Operations used of ${row.name}`} /> : null}
    </li>)}
  </ul>;
}
