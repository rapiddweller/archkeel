import { Drawer } from "./Drawer.js";
import { Fragment, useRef, useState, type KeyboardEvent } from "react";
import type { ArchitectureTree as PublishedTree, Workspace } from "../workspace/contracts.js";
import type { StudioItem } from "../model/studio-model.js";

function isParentLoaded(tree: PublishedTree, parentId: string): boolean {
  if (tree.loadedParents === undefined || tree.loadedParents.has(parentId)) return true;
  return tree.items.get(parentId)?.has_children === false;
}

export function itemLabel(item: StudioItem, root = false): string {
  const name = item.display_name ?? item.name;
  if (root && item.id === "system") return name || "System";
  return name;
}

interface TreeRow {
  item: StudioItem;
  level: number;
  children: readonly StudioItem[];
  expandable: boolean;
  open: boolean;
  loading: boolean;
  error: string | null;
}

function isExpandable(tree: PublishedTree, item: StudioItem, children: readonly StudioItem[]): boolean {
  if (children.length > 0) return true;
  return (item.kind === "component" || item.kind === "part") &&
    item.has_children !== false &&
    !isParentLoaded(tree, item.id);
}

export interface TreeOpenState {
  readonly snapshot: string | undefined;
  readonly map: ReadonlyMap<string, boolean>;
}

/** Discard manual expand flags from older snapshots while preserving toggles within the active snapshot. */
export function snapshotOpenMap(state: TreeOpenState, treeSnapshot: string | undefined): ReadonlyMap<string, boolean> {
  return state.snapshot === treeSnapshot ? state.map : new Map();
}

export function visibleRows(
  tree: PublishedTree,
  open: ReadonlyMap<string, boolean>,
  text: string,
  activeIds: ReadonlySet<string> = new Set(),
): TreeRow[] {
  const visible = new Set<string>();
  const filter = text.trim().toLowerCase();
  if (filter) {
    for (const item of tree.items.values()) {
      if (itemLabel(item, item.id === tree.root.id).toLowerCase().includes(filter) ||
          item.id.toLowerCase().includes(filter)) {
        for (const ancestor of tree.chain(item.id)) visible.add(ancestor.id);
      }
    }
  }
  const rows: TreeRow[] = [];
  function add(item: StudioItem, level: number) {
    if (filter && !visible.has(item.id)) return;
    const children = (tree.children.get(item.id) ?? []).filter(child => !filter || visible.has(child.id));
    const loaded = isParentLoaded(tree, item.id);
    const expandable = isExpandable(tree, item, children);
    const loading = tree.loadingParents?.has(item.id) === true;
    const error = tree.failedParents?.get(item.id) ?? null;
    const expanded = filter !== ""
      ? children.length > 0
      : expandable && (open.get(item.id) ?? (loaded && children.length > 0 && (level < 3 || activeIds.has(item.id))));
    rows.push({ item, level, children, expandable, open: expanded, loading, error });
    if (expanded) for (const child of children) add(child, level + 1);
  }
  add(tree.root, 1);
  return rows;
}

/** Collect scope IDs and strict ancestors of the active selection so selected deep rows auto-expand. */
export function treeActiveIds(
  scope: readonly StudioItem[],
  tree: PublishedTree | null,
  selection: StudioItem | null,
): Set<string> {
  return new Set([
    ...scope.map(item => item.id),
    ...(tree && selection && tree.items.has(selection.id) ? tree.chain(selection.id).slice(0, -1).map(item => item.id) : []),
  ]);
}

export function ArchitectureTree({ workspace, context, kind, revision, hiddenOnSmallScreen }: {
  workspace: Workspace; context: readonly StudioItem[]; kind: string; revision: string | null;
  hiddenOnSmallScreen: boolean;
}) {
  const { tree, mode, selection, scope } = workspace;
  const design = mode === "design";
  const [query, setQuery] = useState("");
  const [expanded, setExpanded] = useState<TreeOpenState>(() => ({ snapshot: undefined, map: new Map() }));
  const [focused, setFocused] = useState<string | null>(null);
  const buttons = useRef(new Map<string, HTMLButtonElement>());
  const current = selection?.id ?? scope.at(-1)?.id;
  const openMap = snapshotOpenMap(expanded, tree?.snapshot);
  const activeIds = treeActiveIds(scope, tree, selection);
  const rows = tree ? visibleRows(tree, openMap, query, activeIds) : [];
  const focusId = rows.some(row => row.item.id === focused) ? focused
    : rows.some(row => row.item.id === current) ? current : rows[0]?.item.id;

  function expand(row: TreeRow, open: boolean) {
    if (!query.trim()) {
      setExpanded(previous => {
        const next = new Map(snapshotOpenMap(previous, tree?.snapshot));
        next.set(row.item.id, open);
        return { snapshot: tree?.snapshot, map: next };
      });
      if (open && tree && !isParentLoaded(tree, row.item.id)) workspace.loadTreeChildren?.(row.item.id);
    }
  }

  function open(row: TreeRow) {
    expand(row, true);
    workspace.open(row.item);
  }

  function navigate(event: KeyboardEvent<HTMLButtonElement>, row: TreeRow, index: number) {
    let next: string | null | undefined;
    switch (event.key) {
      case "ArrowUp": next = rows[index - 1]?.item.id; break;
      case "ArrowDown": next = rows[index + 1]?.item.id; break;
      case "Home": next = rows[0]?.item.id; break;
      case "End": next = rows.at(-1)?.item.id; break;
      case "ArrowLeft":
        if (row.open && !query.trim()) expand(row, false);
        else next = row.item.parent;
        break;
      case "ArrowRight":
        if (row.open) next = row.children[0]?.id;
        else if (row.expandable) expand(row, true);
        break;
      case "Enter":
        open(row);
        break;
      default:
        return;
    }
    event.preventDefault();
    if (next) buttons.current.get(next)?.focus();
  }

  return <Drawer side="left" hiddenOnSmallScreen={hiddenOnSmallScreen}>
    <div className="studio-left-head">
      <h2 className="studio-section-title" id="tree-title">Architecture tree</h2>
      <input type="search" aria-label="Find component" placeholder="Find component…" value={query}
        onChange={event => setQuery(event.currentTarget.value)} />
    </div>
    <div className="studio-left-body">
      {workspace.treeError ? <p role="alert">{workspace.treeError} <button type="button" onClick={workspace.retryTree}>Retry tree</button></p>
        : tree === null ? <p role="status">Loading components…</p>
        : rows.length === 0 ? <p role="status">No components match.</p> : null}
      <div role="tree" aria-labelledby="tree-title">
        {rows.map((row, index) => {
          const { item } = row;
          const name = itemLabel(item, item.id === tree?.root.id);
          return <Fragment key={item.id}>
            <div className="studio-tree-row" data-current={current === item.id}
              aria-busy={row.loading || undefined} style={{ paddingInlineStart: (row.level - 1) * 11 }}>
              {row.expandable && !query.trim() ? <button type="button" className="studio-tree-expand"
                tabIndex={-1} aria-label={`${row.open ? "Collapse" : "Expand"} ${name}`}
                onClick={() => {
                  buttons.current.get(item.id)?.focus();
                  expand(row, !row.open);
                }}>{row.open ? "▾" : "▸"}</button> : <span aria-hidden="true">⊞</span>}
              <button type="button" role="treeitem" aria-level={row.level} aria-selected={current === item.id}
                aria-expanded={row.expandable ? row.open : undefined} data-component-id={item.id}
                tabIndex={focusId === item.id ? 0 : -1} title={name}
                ref={button => {
                  if (!button) return;
                  buttons.current.set(item.id, button);
                  return () => { buttons.current.delete(item.id); };
                }}
                onFocus={() => setFocused(item.id)} onClick={() => workspace.select(item)} onDoubleClick={() => open(row)}
                onKeyDown={event => navigate(event, row, index)}>{name}</button>
            </div>
            {row.open && row.loading ? <p role="status" style={{ paddingInlineStart: row.level * 11 }}>Loading…</p> : null}
            {row.error ? <p role="alert" style={{ paddingInlineStart: row.level * 11 }}>
              {row.error} <button type="button" onClick={() => workspace.loadTreeChildren?.(item.id)}>Retry</button>
            </p> : null}
          </Fragment>;
        })}
      </div>
      {query.trim() && tree?.loadedParents !== undefined ? <p role="status">
        Filter searches loaded branches only. Expand branches or use Search for the full snapshot.
      </p> : null}
      <div className="studio-tree-notes">
        {design ? <>
          <h2 className="studio-section-title">Outside scope</h2>
          {context.length ? <details>
            <summary>{context.length} referenced {context.length === 1 ? "component" : "components"}</summary>
            {context.map(item => <button key={item.id} type="button" onClick={() => workspace.select(item)}
              onDoubleClick={() => workspace.open(item)}>{itemLabel(item)}</button>)}
          </details> : <p>No outside components in this view.</p>}
        </> : null}
        <h2 className="studio-section-title">Workspace</h2>
        <p>{kind}{revision ? ` · Contract revision ${revision}` : ""}</p>
        <p>Stable IDs link the views. Directories define containment.</p>
      </div>
    </div>
  </Drawer>;
}
