# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check Inspector presentation rules without a browser."""

import subprocess
from pathlib import Path

import pytest

pytestmark = pytest.mark.usefixtures("studio_assets")


def test_inspector_presentation_rules() -> None:
    root = Path(__file__).resolve().parents[1]
    script = r"""
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
const source = await readFile("src/archkeel/cli/assets/inspector/view-model.js", "utf8");
const {
  surface, surfaceCount, identity, unpublished, KIND_NOTE, sectionState, count,
  mapConnections, groupConnections,
} = await import("data:text/javascript;base64," + Buffer.from(source).toString("base64"));
const item = { id: "x", name: "x", kind: "component", public_names: [
  { identity: "a:Alpha", display_name: "Alpha" },
  { identity: "b:Beta", display_name: "Beta" },
] };
assert.equal(surface(item, "ALPHA", 50).items[0].identity, "a:Alpha");
assert.equal(surface(item, "missing", 50).matches, 0);
assert.equal(surface(item, "", 1).items.length, 1);
assert.equal(surface(item, "", 1).total, 2);
assert.equal(surfaceCount(1, 2), "1 of 2");
const missing = identity({ id: "f", name: "f", kind: "method", language: "rust" });
assert.deepEqual(missing.missing, ["layer", "path", "status"]);
assert.equal(unpublished(missing.missing), "Not published: layer, path, status");
assert.equal(unpublished([]), null);
assert.equal(KIND_NOTE, "The kind of an exported symbol is not published.");
assert.equal(missing.rows.some(row => ["Layer", "Path", "Status"].includes(row.label)), false);
const published = identity({ id: "f", name: "f", kind: "method", layer: "core", path: "f.rs",
  is_planned: true, module_count: null });
assert.deepEqual(published.missing, ["language"]);
assert.equal(published.rows.find(row => row.label === "Modules").value, "not measured");
assert.equal(published.rows.find(row => row.label === "Status").value, "planned");
const adapter = identity({ id: "component:adapter", name: "Adapter", kind: "component",
  direct_module_count: 1, module_count: 4, direct_child_count: 2 });
assert.equal(adapter.rows.find(row => row.label === "Direct modules").value, "1");
assert.equal(adapter.rows.find(row => row.label === "Subtree modules").value, "4");
assert.equal(adapter.rows.find(row => row.label === "Direct subcomponents").value, "2");
const unknownComponent = identity({ id: "component:skip", name: "Skip", kind: "component",
  direct_module_count: null, module_count: null, direct_child_count: 0 });
assert.equal(
  unknownComponent.rows.find(row => row.label === "Direct modules").value, "not measured"
);
assert.equal(
  unknownComponent.rows.find(row => row.label === "Subtree modules").value, "not measured"
);
assert.equal(unknownComponent.rows.find(row => row.label === "Direct subcomponents").value, "0");
const state = { loaded: true, loading: false, failed: false, count: 0,
  hasMore: false, complete: true, reason: null };
assert.equal(sectionState({ ...state, loaded: false }).label, "Not loaded");
assert.equal(sectionState(state).label, "None (confirmed)");
assert.equal(sectionState({ ...state, count: 1 }).label, "Available");
assert.equal(sectionState({ ...state, complete: false }).label, "Unknown");
assert.equal(sectionState({ ...state, count: null }).label, "Unknown");
assert.equal(sectionState({ ...state, hasMore: true }).label, "Unknown");
assert.equal(sectionState({ ...state, failed: true }).label, "Unknown");
const reason = "Rust call resolution covers direct calls to local functions only.";
assert.equal(sectionState({ ...state, reason }).label, "Unknown");
assert.equal(count(null), "not measured");
assert.equal(count(0), "0");
const edge = { kind: "import", resolution: "resolved", origin: "observed_static" };
const edges = [
  { ...edge, source: "x", target: "y" },
  { ...edge, source: "k", target: null, count: 2 },
  { ...edge, source: "z", target: "x" },
  { ...edge, source: "k", target: "j" },
  { ...edge, source: "z", target: "m" },
];
const items = [{ id: "k", parent: "x" }, { id: "j", parent: "k" },
  { id: "m", parent: "z" }, { id: "z", parent: "m" }];
assert.deepEqual(mapConnections(edges, items, "x"), {
  incoming: [edges[2]], outgoing: edges.slice(0, 2),
});
assert.deepEqual(mapConnections(edges, items, "missing"), { incoming: [], outgoing: [] });
assert.deepEqual(groupConnections([]), []);
const groups = groupConnections([
  ...edges.slice(0, 2),
  { ...edge, kind: "import_site" },
  { ...edge, resolution: "unresolved", count: 0 },
  { ...edge, origin: "unknown" },
]);
assert.deepEqual(groups.map(group => [group.label, group.resolution, group.count]), [
  ["Import", "resolved", 3], ["Import · observed, static", "resolved", 1],
  ["Import", "unresolved", 0], ["Import", "resolved", 1],
]);
assert.deepEqual(groups[0].relations, edges.slice(0, 2));
assert.equal(groups[0].origin, "observed, static");
assert.equal(groups[3].origin, "origin unknown");
assert.equal(new Set(groups.map(group => group.id)).size, 4);
assert.equal(groupConnections([{ ...edge, kind: "new-kind" }])[0].label, "new-kind");
"""
    subprocess.run(["node", "--input-type=module", "-e", script], cwd=root, check=True)


def test_review_distinguishes_trimmed_grants_from_empty_grants() -> None:
    script = r"""
const assert = require('node:assert/strict');
const { RelationshipReview } = require('./src/inspector/RelationshipReview.tsx');
const { createElement } = require('react');
const { renderToStaticMarkup } = require('react-dom/server');
function render(truncated, drilldown) {
  const data = { contract_grants: [], findings: [], coverage_gaps: [], observed_accesses: [],
    known_targets: [], unresolved_sites: [], planned_declarations: [], migration_candidates: [],
    verification_evidence_present: true, counts: { underlying_sites: 0, unresolved_sites: null },
    condition_counts: { covered: 0, uncovered: 0, planned_unobserved: 0, undecided: 0 },
    truncated, drilldown };
  return renderToStaticMarkup(createElement(RelationshipReview,
    { review: { status: 'ready', data } }));
}
const trimmed = render(true, { contract_grants: { returned: 0, total: 1 },
  findings: { returned: 0, total: 119 } });
assert.doesNotMatch(trimmed, /No declared requires grant|No Eval findings/);
assert.match(trimmed, /0 of 1 shown/);
assert.match(trimmed, /0 of 119 shown/);
for (const drilldown of [undefined, { coverage_gaps: { returned: 0, total: 3 } }]) {
  const partial = render(true, drilldown);
  assert.doesNotMatch(partial, /No declared requires grant|No Eval findings|None in scope/);
  assert.doesNotMatch(partial, /<ul[^>]*><\/ul>/);
  assert.match(partial, /Planned declarations \(0 shown · total unknown\)/);
  assert.match(partial, /Known targets \(0 shown · total unknown\)/);
  assert.match(partial, /The total is unknown/);
}
assert.match(render(false), /No declared requires grant matches this scope/);
const emptyFindings = render(true, { findings: { returned: 0, total: 0 } });
assert.match(emptyFindings, /No Eval findings in this scope/);
"""
    _render_review(script)


def test_review_separates_unit_counts_partial_coverage_and_missing_evidence() -> None:
    _render_review(r"""
const assert = require('node:assert/strict');
const { RelationshipReview } = require('./src/inspector/RelationshipReview.tsx');
const { createElement } = require('react');
const { renderToStaticMarkup } = require('react-dom/server');
const base = {
  snapshot: "snap", snapshot_id: "snap", verification_mode: "verification",
  verification_evidence_present: true, missing_verification_evidence: null,
  live_contract_revision: null, evaluated_contract_revision: null,
  source_commit: null, source_digest: null, input_freshness: "fresh", freshness: "fresh",
  stored_integrity: "verified", stored_integrity_reason: "ok",
  consumer: "consumer", provider: "provider", component: "", direction: "", scope_only: false,
  contract_grants: [], planned_declarations: [], migration_candidates: [],
  observed_accesses: [], known_targets: [], unresolved_sites: [], findings: [], coverage_gaps: [],
  condition_counts: { covered: 0, uncovered: 0, planned_unobserved: 0, undecided: 0 },
  component_boundary: null, truncated: false, next_cursor: null,
};
const partialZero = renderToStaticMarkup(createElement(RelationshipReview, {
  review: {
    status: "ready",
    data: {
      ...base,
      coverage: { complete: false, truncated: true, call_coverage_partial: true },
      counts: {
        drawn_relationships: 0, underlying_sites: 0, omitted_relationships: 0,
        unresolved_sites: 0, import_statements: null, imported_names: 3, call_sites: 2,
        declared_grants: 1, unit: "relationships_and_sites", scope: "pair:consumer->provider",
      },
    },
  },
  selectedRelation: { kind: "call", kindLabel: "Call (call)", unresolvedTarget: false },
}));
assert.match(partialZero, /Broader pair context/);
assert.match(partialZero, /Import statements<\/dt><dd>not measured<\/dd>/);
assert.doesNotMatch(partialZero, /Import statements<\/dt><dd>0<\/dd>/);
assert.match(partialZero, /Imported names<\/dt><dd>3<\/dd>/);
assert.match(partialZero, /Call sites<\/dt><dd>2<\/dd>/);
assert.match(partialZero, /Declared grants<\/dt><dd>1<\/dd>/);
assert.match(partialZero, /Partial coverage/);
assert.match(partialZero, /coverage is partial, so absence is not proven/);

const missingEvidence = renderToStaticMarkup(createElement(RelationshipReview, {
  review: {
    status: "ready",
    data: {
      ...base,
      coverage: { complete: true, truncated: false },
      counts: {
        drawn_relationships: 0, underlying_sites: null, omitted_relationships: 0,
        unresolved_sites: null, import_statements: null, imported_names: null, call_sites: null,
        declared_grants: 1, unit: "relationships_and_sites", scope: "pair:consumer->provider",
      },
    },
  },
}));
assert.match(missingEvidence, /Import statements<\/dt><dd>not measured<\/dd>/);
assert.match(missingEvidence, /Call sites<\/dt><dd>not measured<\/dd>/);
assert.match(missingEvidence, /missing evidence, not zero/);

// Omitted call_coverage_partial, null truncated, or missing coverage must fail closed.
const omittedCallCov = renderToStaticMarkup(createElement(RelationshipReview, {
  review: {
    status: "ready",
    data: {
      ...base,
      coverage: { complete: true, truncated: false },
      counts: {
        drawn_relationships: 0, underlying_sites: 0, omitted_relationships: 0,
        unresolved_sites: 0, import_statements: 0, imported_names: 0, call_sites: 0,
        declared_grants: 1, unit: "relationships_and_sites", scope: "pair:consumer->provider",
      },
    },
  },
}));
assert.match(omittedCallCov, /call coverage is not confirmed/);
assert.match(omittedCallCov, /coverage is partial, so absence is not proven/);

const nullTruncated = renderToStaticMarkup(createElement(RelationshipReview, {
  review: {
    status: "ready",
    data: {
      ...base,
      coverage: { complete: true, truncated: null, call_coverage_partial: false },
      counts: {
        drawn_relationships: 0, underlying_sites: 0, omitted_relationships: 0,
        unresolved_sites: 0, import_statements: 0, imported_names: 0, call_sites: 0,
        declared_grants: 1, unit: "relationships_and_sites", scope: "pair:consumer->provider",
      },
    },
  },
}));
assert.match(nullTruncated, /snapshot truncation status is unknown/);
assert.match(nullTruncated, /coverage is partial, so absence is not proven/);

const missingCoverage = renderToStaticMarkup(createElement(RelationshipReview, {
  review: {
    status: "ready",
    data: {
      ...base,
      coverage: null,
      counts: {
        drawn_relationships: 0, underlying_sites: 0, omitted_relationships: 0,
        unresolved_sites: 0, import_statements: 0, imported_names: 0, call_sites: 0,
        declared_grants: 1, unit: "relationships_and_sites", scope: "pair:consumer->provider",
      },
    },
  },
}));
assert.match(missingCoverage, /Coverage status is not published/);
assert.match(missingCoverage, /coverage is partial, so absence is not proven/);

const completeZero = renderToStaticMarkup(createElement(RelationshipReview, {
  review: {
    status: "ready",
    data: {
      ...base,
      coverage: { complete: true, truncated: false, call_coverage_partial: false },
      counts: {
        drawn_relationships: 0, underlying_sites: 0, omitted_relationships: 0,
        unresolved_sites: 0, import_statements: null, imported_names: 0, call_sites: 0,
        declared_grants: 1, unit: "relationships_and_sites", scope: "pair:consumer->provider",
      },
    },
  },
}));
assert.doesNotMatch(completeZero, /Partial coverage/);
assert.match(completeZero, /Import statements<\/dt><dd>not measured<\/dd>/);
assert.doesNotMatch(completeZero, /Import statements<\/dt><dd>0<\/dd>/);
assert.match(completeZero, /No observed access sites in this scope\.<\/p>/);

// External/unowned resolved target (no consumer/provider pair) never renders "for  → ".
const externalTarget = renderToStaticMarkup(createElement(RelationshipReview, {
  review: {
    status: "ready",
    data: {
      ...base,
      consumer: "",
      provider: "",
      component: "consumer",
      direction: "out",
      coverage: { complete: true, truncated: false, call_coverage_partial: false },
      counts: {
        drawn_relationships: 0, underlying_sites: 0, omitted_relationships: 0,
        unresolved_sites: 0, import_statements: 0, imported_names: 0, call_sites: 0,
        declared_grants: 0, unit: "relationships_and_sites", scope: "component:consumer:out",
      },
    },
  },
  selectedRelation: {
    kind: "import_site",
    kindLabel: "Import · observed, static (import_site)",
    unresolvedTarget: false,
  },
}));
assert.match(externalTarget, /Broader consumer context/);
assert.match(
  externalTarget,
  /Target is outside owned components; broader outbound evidence for consumer/,
);
assert.doesNotMatch(externalTarget, /Broader pair context|for\s+→/);
""")


def test_selected_relation_avoids_duplicate_bundle_identity_and_open_edge_details() -> None:
    _render_review(r"""
const assert = require('node:assert/strict');
const { SelectedRelation } = require('./src/inspector/SelectedRelation.tsx');
const { createElement } = require('react');
const { renderToStaticMarkup } = require('react-dom/server');
const response = {
  snapshot: "s1", parent: "system", view: "components", items: [], groups: [], scope_chain: [],
  stubs: [], edges: [], next_cursor: null, total: 0, group_total: 0, stub_total: 0, edge_total: 0,
  scope_complete: true,
  coverage: { complete: true, truncated: false, call_coverage_partial: false },
  scope_counts: {
    internal: { drawn: 0, underlying: 0, not_drawn: 0 },
    boundary: { drawn: 0, underlying: 0, not_drawn: 0 },
    external: { drawn: 0, underlying: 0, not_drawn: 0 },
    untargeted: { drawn: 0, underlying: 0, not_drawn: 0 },
  },
};
const edge = {
  id: "call:1", source: "component:a", target: "component:b",
  source_name: "a", target_name: "b", kind: "call", resolution: "resolved",
  scope_class: "internal", origin: "observed_static", drawn: true, count: 2,
};
const bundleMarkup = renderToStaticMarkup(createElement(SelectedRelation, {
  edge: null,
  bundle: {
    source: { id: "component:a", name: "a", kind: "component" },
    target: { id: "component:b", name: "b", kind: "component" },
    kind: "calls",
    origin: "observed_static",
    relations: [edge],
  },
  response,
  known: [],
  complete: true,
}));
assert.equal((bundleMarkup.match(/class="inspector-identity"/g) || []).length, 1);

const edgeMarkup = renderToStaticMarkup(createElement(SelectedRelation, {
  edge, bundle: null, response, known: [], complete: true,
}));
assert.doesNotMatch(edgeMarkup, /<details open=""[^>]*><summary>Relation<\/summary>/);
assert.match(edgeMarkup, /<details><summary>Relation<\/summary>/);
""")


def test_focused_finding_keeps_the_selected_evidence_even_outside_the_first_page() -> None:
    _render_review(r"""
const assert = require('node:assert/strict');
const { RelationshipReview } = require('./src/inspector/RelationshipReview.tsx');
const { createElement } = require('react');
const { renderToStaticMarkup } = require('react-dom/server');
function render(id, line, snapshot = "snap") {
  const finding = { id, rule: "REQUIRES", cause: "missing_port", source_component: "a",
    target_component: "b", locations: [{path:"cart.ts",line}], source_references: ["ref-" + line] };
  return renderToStaticMarkup(createElement(RelationshipReview, {
    review: { status: "loading", data: null }, focus: { snapshot, finding }, snapshot: "snap"
  }));
}
const first = render("VIO-1", 42);
assert.match(first, /VIO-1/);
assert.match(first, /REQUIRES/);
assert.match(first, /Open source at cart.ts:42/);
const second = render("VIO-2", 78);
assert.match(second, /VIO-2/);
assert.match(second, /Open source at cart.ts:78/);
assert.doesNotMatch(second, /cart.ts:42|VIO-1/);
const anonymous = render(null, 60);
assert.match(anonymous, /ID not published/);
assert.match(anonymous, /Open source at cart.ts:60/);
assert.doesNotMatch(render("VIO-2", 78, "older"), /VIO-2|cart.ts:78/);
const noSite = renderToStaticMarkup(createElement(RelationshipReview, {
  review: { status: "idle", data: null }, snapshot: "snap", focus: { snapshot: "snap",
    finding: { id: null, rule: "REQUIRES", cause: "undeclared", locations: [],
      source: "order.submit", target: "item.reserve", evidence: ["ev-first", "ev-last"] } }
}));
assert.match(noSite, /order\.submit/);
assert.match(noSite, /item\.reserve/);
assert.match(noSite, /ev-first.*ev-last/);
assert.match(noSite, /Site location not published/);
assert.doesNotMatch(noSite, /Architecture intent vs implementation/);
""")


def test_call_evidence_distinguishes_all_six_states() -> None:
    root = Path(__file__).resolve().parents[1]
    script = r"""
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
const source = await readFile("src/archkeel/cli/assets/inspector/call-evidence.js", "utf8");
const { evidenceLabel, incomingEvidence, outgoingEvidence } = await import(
  "data:text/javascript;base64," + Buffer.from(source).toString("base64")
);
assert.deepEqual(evidenceLabel, {
  direct: "Resolved",
  partial: "Partially resolved",
  snapshot: "Scan declaration",
  index: "Index declaration",
  candidate: "Candidate",
  unknown: "Unresolved",
});
assert.equal(incomingEvidence({ resolution: "resolved" }), "direct");
assert.equal(incomingEvidence({ resolution: "local" }), "direct");
assert.equal(incomingEvidence({ resolution: "partially_resolved" }), "partial");
assert.equal(
  incomingEvidence({ resolution: "source_candidate", declaration_origin: "snapshot" }),
  "snapshot",
);
assert.equal(
  incomingEvidence({ resolution: "source_candidate", declaration_origin: "index" }),
  "index",
);
assert.equal(incomingEvidence({ resolution: "source_candidate" }), "candidate");
assert.equal(incomingEvidence({ resolution: "candidate" }), "candidate");
assert.equal(incomingEvidence({ resolution: "unresolved" }), "unknown");

assert.equal(outgoingEvidence({ resolution: "resolved", target: "d1" }), "direct");
assert.equal(outgoingEvidence({ resolution: "resolved", target: null }), "unknown");
assert.equal(outgoingEvidence({ resolution: "partially_resolved", target: "d1" }), "partial");
assert.equal(
  outgoingEvidence({
    resolution: "unresolved", target: null, declaration_target: { id: "d1", name: "a" },
  }),
  "snapshot",
);
assert.equal(outgoingEvidence({ resolution: "source_candidate", target: null }), "candidate");
assert.equal(outgoingEvidence({ resolution: "candidate", target: null }), "candidate");
assert.equal(outgoingEvidence({ resolution: "unresolved", target: null }), "unknown");
"""
    subprocess.run(["node", "--input-type=module", "-e", script], cwd=root, check=True)


def test_review_unit_counts_never_reconstructs_import_statements() -> None:
    from archkeel.explorer.review.unit_counts import review_unit_counts

    # Python `import app.lib` + `app.lib.f()` emits multiple import_site rows; never reconstruct
    # a written statement count from evidence IDs or line numbers.
    module_member_use = review_unit_counts(
        [
            {
                "relation_id": "imp:1",
                "kind": "import_site",
                "part": "py",
                "evidence_id": "EVD-1",
                "locations": [{"path": "use.py", "line": 1}],
            },
            {
                "relation_id": "imp:2",
                "kind": "import_site",
                "part": "py",
                "evidence_id": "EVD-2",
                "locations": [{"path": "use.py", "line": 3}],
            },
        ],
        [],
        has_scan=True,
        grant_count=1,
    )
    assert module_member_use.import_statements is None
    assert module_member_use.imported_names == 2
    assert module_member_use.declared_grants == 1

    # Shared evidence_id or same-line distinct statements must also keep import_statements None.
    same_line_and_grouped = review_unit_counts(
        [
            {
                "relation_id": "imp:a",
                "kind": "import_site",
                "part": "py",
                "evidence_id": "EVD-SHARED",
                "locations": [{"path": "use.py", "line": 1}],
            },
            {
                "relation_id": "imp:b",
                "kind": "import_site",
                "part": "py",
                "locations": [{"path": "use.py", "line": 1}],
            },
        ],
        [],
        has_scan=True,
        grant_count=0,
    )
    assert same_line_and_grouped.import_statements is None
    assert same_line_and_grouped.imported_names == 2

    # Even with zero observed import_site rows, import_statements remains None until published.
    empty = review_unit_counts([], [], has_scan=True, grant_count=0)
    assert empty.import_statements is None
    assert empty.imported_names == 0
    assert empty.call_sites == 0


def _render_review(script: str) -> None:
    studio = Path(__file__).resolve().parents[1] / "src/studio"
    bundle = subprocess.run(
        ["node_modules/.bin/esbuild", "--bundle", "--platform=node", "--packages=external"],
        cwd=studio,
        input=script,
        text=True,
        stdout=subprocess.PIPE,
        check=True,
    )
    subprocess.run(["node"], cwd=studio, input=bundle.stdout, text=True, check=True)
