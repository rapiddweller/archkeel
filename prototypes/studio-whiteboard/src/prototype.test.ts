import { describe, expect, it } from 'vitest';
import { apply, type Draft } from './contract/authoring';
import { fromBundle, toBundle } from './contract/bundle';
import { buildTree } from './contract/tree';
import { formatType, parseType, umlType } from './contract/typeexpr';
import { validate } from './contract/validate';
import { WORKSPACES } from './contract/workspaces';
import { project } from './views/project';

const ws = (key: string) => WORKSPACES.find((w) => w.key === key)!;
const draftOf = (key: string): Draft => ({ files: ws(key).files, revision: 1 });

describe('inputs', () => {
  it.each(WORKSPACES.map((w) => w.key))('%s is valid against the v6 review schema and SM checks', (key) => {
    expect(validate(ws(key).files)).toEqual([]);
  });

  it('derives containment from directories', () => {
    const tree = buildTree(ws('archkeel-system').files);
    expect(tree.byId.get(tree.root)!.children).toEqual(['core', 'report-explorer', 'shell', 'studio']);
    expect(tree.byId.get('assembly')!.parent).toBe('model');
    // map-page: shared-query lives in src/archkeel/query with no node between it and the root.
    const mapPage = buildTree(ws('map-page').files);
    expect(mapPage.byId.get('shared-query')!.parent).toBe(mapPage.root);
  });
});

describe('type notation', () => {
  it.each([
    'text',
    'studio-model.MapResponse',
    'optional<text>',
    'list<tuple<optional<Conformity>, optional<result<unit, text>>>>',
    'map<text, list<number>>',
  ])('round-trips %s', (text) => {
    expect(formatType(parseType(text))).toBe(text);
  });

  it('refuses unknown or malformed forms', () => {
    expect(() => parseType('list<text')).toThrow();
    expect(() => parseType('text<number>')).toThrow();
    expect(() => parseType('tuple<text>')).toThrow();
    expect(() => parseType('text | null')).toThrow();
  });

  it('renders UML labels', () => {
    expect(umlType(parseType('optional<text>'))).toBe('string | null');
    expect(umlType(parseType('list<studio-model.StudioItem>'))).toBe('StudioItem[]');
  });
});

describe('views', () => {
  const tree = buildTree(ws('archkeel-system').files);

  it('system view shows the four top components and lifted grants', () => {
    const d = project(tree, 'system', tree.root);
    expect(d.cards.map((c) => c.id).sort()).toEqual(['core', 'report-explorer', 'shell', 'studio']);
    expect(d.edges.map((e) => `${e.source}->${e.target}:${e.label}`).sort()).toEqual([
      'report-explorer->core:published_frame',
      'shell->core:contract, verify',
      'studio->shell:http',
    ]);
  });

  it('component view of core shows its children and outside consumers as context', () => {
    const d = project(tree, 'components', 'core');
    expect(d.cards.filter((c) => c.kind === 'component' && !c.context)).toHaveLength(8);
    expect(d.edges.some((e) => e.source === 'orchestration' && e.target === 'eval' && e.required)).toBe(true);
  });

  it('internal view of model frames its children and shows outside providers and consumers', () => {
    const d = project(tree, 'internal', 'model');
    expect(d.cards.find((c) => c.kind === 'frame')).toBeTruthy();
    const ctx = d.cards.filter((c) => c.kind === 'component' && c.context).map((c) => c.id).sort();
    expect(ctx).toEqual(['contract', 'eval', 'facts', 'orchestration', 'publisher']);
  });

  it('interface view of eval shows the typed interface, its data types and consumers', () => {
    const d = project(tree, 'interface', 'eval');
    const ids = d.cards.map((c) => c.id);
    expect(ids).toEqual(expect.arrayContaining(['if:eval/evaluation', 'dt:eval.EvaluationInput', 'dt:eval.EvaluationResult', 'dt:eval.Conformity', 'orchestration', 'publisher']));
    expect(d.edges).toContainEqual(expect.objectContaining({ source: 'orchestration', target: 'if:eval/evaluation', label: 'evaluate', required: true }));
  });
});

describe('authoring', () => {
  it('applies an edit and moves the revision', () => {
    const out = apply(draftOf('archkeel-system'), { kind: 'addComponent', parent: 'core', id: 'cache', responsibility: 'Keep results.', planned: true }, 1, 'agent');
    expect(out.ok).toBe(true);
    if (!out.ok) return;
    expect(out.draft.revision).toBe(2);
    expect(out.draft.files.nodes['core/cache']).toMatchObject({ id: 'cache', lifecycle: 'planned', decided_by: 'agent' });
  });

  it('refuses a stale revision and keeps the state', () => {
    const out = apply(draftOf('archkeel-system'), { kind: 'setLayer', id: 'eval', layer: 'evaluation' }, 0, 'agent');
    expect(out).toMatchObject({ ok: false });
  });

  it('refuses an edit that adds a problem (a grant through an unknown operation)', () => {
    const grant = { component: 'eval', rationale: 'x', through: ['evaluation.decide'] };
    const out = apply(draftOf('archkeel-system'), { kind: 'putGrant', id: 'store', grant }, 1, 'architect');
    expect(out.ok).toBe(false);
    if (!out.ok) expect(out.reason).toContain('SM3');
  });

  it('refuses an edit that breaks the schema (operation name with a dash)', () => {
    const out = apply(draftOf('map-page'), { kind: 'putOperation', id: 'studio-api', iface: 'map', oldName: null, op: { name: 'fetch-all' } }, 1, 'architect');
    expect(out.ok).toBe(false);
  });

  it('export and load give the same contract', () => {
    const files = ws('map-page').files;
    expect(fromBundle(JSON.parse(JSON.stringify(toBundle(files))))).toEqual(files);
  });
});
