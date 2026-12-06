import type { ContractFiles, ContractNode, LayoutFile } from './model';

// Inputs, read in place. Two real v6 example trees from the review branch and one
// tree converted from the contract-5 Target fixture (scripts/convert_v5_fixture.py).

export interface Workspace {
  key: string;
  title: string;
  provenance: string;
  files: ContractFiles;
}

type Glob = Record<string, unknown>;

function collect(glob: Glob, base: string): ContractFiles {
  const files: ContractFiles = { nodes: {}, layouts: {} };
  for (const [path, mod] of Object.entries(glob)) {
    const rel = path.slice(path.indexOf(base) + base.length).replace(/^\//, '');
    const cut = rel.lastIndexOf('/');
    const dir = cut < 0 ? '' : rel.slice(0, cut);
    const name = rel.slice(cut + 1);
    const doc = (mod as { default: unknown }).default;
    if (name === '.archkeel.json') files.nodes[dir] = doc as ContractNode;
    else if (name === '.archkeel.layout.json') files.layouts[dir] = doc as LayoutFile;
  }
  return files;
}

const system = import.meta.glob('../../examples/archkeel-system/**/.archkeel*.json', { eager: true });
const systemRoot = import.meta.glob('../../examples/archkeel-system/.archkeel*.json', { eager: true });
const minimal = import.meta.glob('../../../../docs/review/contract-minimal/examples/minimal/valid/**/.archkeel*.json', { eager: true });
const minimalRoot = import.meta.glob('../../../../docs/review/contract-minimal/examples/minimal/valid/.archkeel*.json', { eager: true });
const mapPage = import.meta.glob('../../../../docs/review/contract-minimal/examples/map-page/valid/**/.archkeel*.json', { eager: true });
const mapPageRoot = import.meta.glob('../../../../docs/review/contract-minimal/examples/map-page/valid/.archkeel*.json', { eager: true });

export const WORKSPACES: Workspace[] = [
  {
    key: 'archkeel-system',
    title: 'ArchKeel system (contract-5 fixture, converted)',
    provenance: 'fixtures/archkeel-target @ 28f1e5f10, converted to v6; Eval interface typed after the 5.0 goal example. Illustrative target.',
    files: collect({ ...systemRoot, ...system }, 'examples/archkeel-system'),
  },
  {
    key: 'map-page',
    title: 'MapPage (real v6 example)',
    provenance: 'docs/review/contract-minimal/examples/map-page/valid @ 068c980f8',
    files: collect({ ...mapPageRoot, ...mapPage }, 'map-page/valid'),
  },
  {
    key: 'minimal',
    title: 'Minimal Core (real v6 example)',
    provenance: 'docs/review/contract-minimal/examples/minimal/valid @ 068c980f8',
    files: collect({ ...minimalRoot, ...minimal }, 'minimal/valid'),
  },
];
