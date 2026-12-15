# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Drive the grouped findings control with bounded responses, including a rescan."""

import subprocess
from pathlib import Path

from explorer_support import browser, serve


def test_group_and_detail_continue_on_their_own_cursor(tmp_path: Path) -> None:
    studio = Path(__file__).resolve().parents[1] / "src/studio"
    script = """
import { createElement, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { GroupedFindings } from './src/application/GroupedFindings.tsx';
import { relationshipContextFromPair } from './src/workspace/relationship-context.ts';
import { useReviewState } from './src/workspace/review-state.ts';
let changed = true;
window.reviews = [];
window.fetch = async path => {
  const params = new URL(path, location.href).searchParams;
  if (path.startsWith('/api/v1/review?')) {
    window.reviews.push(Object.fromEntries(params));
    return new Response('No relationship evidence', {status: 404});
  }
  const groups = params.has('group_by');
  if (params.get('group_by') === 'pair_binding') {
    return Response.json({snapshot:'saved', freshness:'fresh', rationales:{}, items:[
      {consumer:'shop', provider:'B', cause:'denied', observed_binding:'B.read',
       rule_ids:['R'], count:1, sample_finding_ids:['F27']}],
      group_by:'pair_binding', total_findings:1, total:1, truncated:false, next_cursor:null});
  }
  if (params.get('match') === 'pair_binding' && params.get('observed_binding') === 'B.read'
      && params.get('consumer') === 'shop' && params.get('provider') === 'B'
      && params.get('cause') === 'denied' && !params.has('cursor')) {
    return Response.json({snapshot:'saved', freshness:'fresh', rationales:{}, items:[
      {id:'F27', source:'cart', rule:'R', source_component:'shop', target_component:'B',
       cause:'denied', observed_binding:'B.read', contract_declaration:'shop#requires.B',
       guidance:'Check the public operation.', target:'B.read.total', locations:[], evidence:[]}],
      total:1, truncated:false, next_cursor:null});
  }
  const more = params.get('cursor') === (groups ? 'groups' : 'details');
  const stale = more && !groups && changed;
  if (stale) changed = false;
  if (params.get('cause') === 'c1') {
    return Response.json({snapshot:'saved', freshness:'fresh', rationales:{}, items:[],
      total:1, truncated:true, next_cursor:null});
  }
  if (params.get('cause') === 'c2') {
    return Response.json({snapshot:'saved', freshness:'fresh', rationales:{}, items:[
      {id:'F26', source:'cart', rule:'R', source_component:null, target_component:'B',
       cause:'c2', target:null, locations:[], evidence:[]}],
      total:1, truncated:false, next_cursor:null});
  }
  const valid = params.get('component') === 'shop' && params.get('rule') === 'R' &&
    (groups || (params.get('match') === 'pair_cause' && !params.has('provider')
      && params.get('consumer') === 'shop' && params.get('cause') === 'c0'));
  if (!valid) return new Response('Wrong filters', {status: 400});
  const items = Array.from({length: more ? 1 : 25}, (_, index) => {
    const i = more ? 25 : index;
    return groups
      ? {consumer:i === 2 ? null : 'shop', provider:i === 2 || i === 3 ? 'B' : null,
         cause:'c'+i, rule_ids:['R'],
         count:i === 0 ? 26 : 1, sample_finding_ids:[]}
      : {id:'F'+i, source:'cart', rule:'R', source_component:'shop', target_component:null,
         cause:'c0', target:null, locations:[{path:'cart.ts', line:i+1}], evidence:[]};
  });
  return Response.json({snapshot: stale ? 'new' : 'saved', freshness:'fresh', rationales:{},
    total:26, items, truncated:!more, next_cursor:more ? null : groups ? 'groups' : 'details',
    ...(groups ? {group_by:'pair_cause', total_findings:51} : {})});
};
const scope = [{id:'component:A', kind:'component', name:'A'}];
function Findings() {
  const [context, select] = useState(null);
  const review = useReviewState({active:!!context, snapshotId:'saved', artifactVersion:1,
    contractRevision:null, interfaceProvider:null, relationshipContext:context,
    selection:null, scope, neighborFocus:'all'});
  return createElement('main', {'data-status':review.status}, createElement(GroupedFindings, {
    open:true, available:true, rule:'R', component:'shop', snapshot:'saved',
    onActivateFinding: input => {
      window.selected = input.finding;
      select(relationshipContextFromPair(input, new Map()));
    }
  }));
}
createRoot(document.body).render(createElement(Findings));
"""
    subprocess.run(
        ["node_modules/.bin/esbuild", "--bundle", f"--outfile={tmp_path / 'test.js'}"],
        cwd=studio,
        input=script,
        text=True,
        check=True,
    )
    (tmp_path / "index.html").write_text('<body><script src="test.js"></script></body>')
    with serve(tmp_path) as url, browser(tmp_path / "profile") as page:
        page.send("Page.navigate", url=url)
        page.wait("document.body.innerText.includes('25 of 26 groups')", timeout=5)
        page.evaluate("document.querySelector('[aria-expanded=false]').click()")
        page.wait("document.body.innerText.includes('25 of 26 findings')", timeout=5)
        page.evaluate(
            "document.querySelector('.verification-grouped button[data-more=groups]').click()"
        )
        page.wait("document.querySelectorAll('.verification-grouped-row').length === 26", timeout=5)
        next_detail = "document.querySelector('.verification-grouped button[data-more=findings]')"
        page.evaluate(f"{next_detail}.click()")
        page.wait(
            "document.querySelector('[role=alert]')?.innerText.includes('snapshot')", timeout=5
        )
        assert (
            page.evaluate("document.querySelectorAll('.verification-canonical-item').length") == 25
        )
        page.evaluate(f"{next_detail}.click()")
        page.wait("document.body.innerText.includes('26 of 26 findings')", timeout=5)
        page.evaluate(
            "document.querySelector('.verification-canonical-item:last-child button').click()"
        )
        page.wait("window.selected?.id === 'F25'", timeout=5)
        assert page.evaluate("window.selected.locations[0].line") == 26

        page.evaluate("document.querySelector('[data-cause=c1] [aria-expanded=false]').click()")
        page.wait("document.body.innerText.includes('Partial result')", timeout=5)
        assert page.evaluate("document.body.innerText.includes('0 of 1 findings loaded')")

        page.evaluate("document.querySelector('[data-cause=c2] [aria-expanded=false]').click()")
        detail = "document.querySelector('[data-cause=c2] .verification-canonical-item button')"
        page.wait(f"!!{detail}", timeout=5)
        page.evaluate(f"{detail}.click()")
        page.wait("window.selected?.id === 'F26'", timeout=5)
        assert page.evaluate("window.reviews") == []
        assert page.evaluate("document.querySelector('main').dataset.status") == "idle"
        assert page.evaluate("document.querySelectorAll('.verification-pair-btn').length") == 1
        page.evaluate("document.querySelector('[data-cause=c3] .verification-pair-btn').click()")
        page.wait("window.reviews.length === 1", timeout=5)
        assert page.evaluate("window.reviews[0].consumer") == "shop"
        assert page.evaluate("window.reviews[0].provider") == "B"
        page.evaluate("document.querySelector('input[type=checkbox]').click()")
        page.wait("document.body.innerText.includes('B.read')", timeout=5)
        assert page.evaluate("document.querySelectorAll('.verification-grouped-row').length") == 1
        page.evaluate("document.querySelector('[aria-expanded=false]').click()")
        page.wait("document.body.innerText.includes('shop#requires.B')", timeout=5)
        assert page.evaluate("document.body.innerText.includes('B.read.total')")
        assert page.evaluate("document.body.innerText.includes('Check the public operation.')")
        copied = page.evaluate(
            "JSON.parse(document.querySelector('.verification-grouped-row .mcp-copy button').title)"
        )
        assert copied["arguments"]["observed_binding"] == "B.read"
        assert copied["arguments"]["match"] == "pair_binding"
        assert copied["arguments"]["snapshot"] == "saved"
