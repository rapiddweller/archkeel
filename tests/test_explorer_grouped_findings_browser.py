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
import { createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { GroupedFindings } from './src/application/GroupedFindings.tsx';
let changed = true;
window.fetch = async path => {
  const params = new URL(path, location.href).searchParams;
  const groups = params.has('group_by');
  const more = params.get('cursor') === (groups ? 'groups' : 'details');
  const stale = more && !groups && changed;
  if (stale) changed = false;
  if (params.get('cause') === 'c1') {
    return Response.json({snapshot:'saved', freshness:'fresh', rationales:{}, items:[],
      total:1, truncated:true, next_cursor:null});
  }
  const valid = params.get('component') === 'shop' && params.get('rule') === 'R' &&
    (groups || (params.get('match') === 'pair_cause' && !params.has('provider')
      && params.get('consumer') === 'shop' && params.get('cause') === 'c0'));
  if (!valid) return new Response('Wrong filters', {status: 400});
  const items = Array.from({length: more ? 1 : 25}, (_, index) => {
    const i = more ? 25 : index;
    return groups
      ? {consumer:'shop', provider:null, cause:'c'+i, rule_ids:['R'],
         count:i === 0 ? 26 : 1, sample_finding_ids:[]}
      : {id:'F'+i, source:'cart', rule:'R', source_component:'shop', target_component:null,
         cause:'c0', target:null, locations:[{path:'cart.ts', line:i+1}], evidence:[]};
  });
  return Response.json({snapshot: stale ? 'new' : 'saved', freshness:'fresh', rationales:{},
    total:26, items, truncated:!more, next_cursor:more ? null : groups ? 'groups' : 'details',
    ...(groups ? {group_by:'pair_cause', total_findings:51} : {})});
};
createRoot(document.body).render(createElement(GroupedFindings, {
  open:true, available:true, rule:'R', component:'shop', snapshot:'saved',
  onActivateFinding: selection => window.selected=selection.finding
}));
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
