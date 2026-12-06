import type { ContractFiles, ContractNode, LayoutFile } from './model';

// Export and load: one JSON file that maps each repository path to its document.
// The paths are the real file names, so the bundle can be written back as a tree.

export interface Bundle {
  format: 'archkeel-contract-tree-bundle-1';
  files: Record<string, unknown>;
}

const join = (dir: string, name: string) => (dir === '' ? name : `${dir}/${name}`);

export function toBundle(files: ContractFiles): Bundle {
  const out: Record<string, unknown> = {};
  for (const [dir, doc] of Object.entries(files.nodes)) out[join(dir, '.archkeel.json')] = doc;
  for (const [dir, doc] of Object.entries(files.layouts)) out[join(dir, '.archkeel.layout.json')] = doc;
  return { format: 'archkeel-contract-tree-bundle-1', files: out };
}

/** Shape check only; the content is then validated against the schema like any input. */
export function fromBundle(raw: unknown): ContractFiles {
  if (typeof raw !== 'object' || raw === null || !('format' in raw) || raw.format !== 'archkeel-contract-tree-bundle-1' || !('files' in raw)) {
    throw new Error('Not an archkeel-contract-tree-bundle-1 file');
  }
  const files: ContractFiles = { nodes: {}, layouts: {} };
  for (const [path, doc] of Object.entries(raw.files as Record<string, unknown>)) {
    if (typeof doc !== 'object' || doc === null) throw new Error(`${path} is not a JSON object`);
    const cut = path.lastIndexOf('/');
    const dir = cut < 0 ? '' : path.slice(0, cut);
    const name = path.slice(cut + 1);
    if (name === '.archkeel.json') files.nodes[dir] = doc as ContractNode;
    else if (name === '.archkeel.layout.json') files.layouts[dir] = doc as LayoutFile;
    else throw new Error(`${path} is not a contract or layout file`);
  }
  return files;
}
