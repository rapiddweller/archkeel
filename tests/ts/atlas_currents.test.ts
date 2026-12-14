import assert from "node:assert/strict";
import { test } from "node:test";
import type { AtlasData } from "../../src/studio/src/api/studio-api.js";
import { groupsFor } from "../../src/studio/src/atlas/chart.js";

const component = (id: string) => ({
  id, label: id, part: null, layer: null, module_count: 0, physical_lines: 0, unmeasured_modules: 0,
});
const route = (source: string, target: string, count: number) => ({ source, target, count, covered: 0, undecided: 0 });

// Counter-example from the ArchKeel self-scan: `shell -> shell` 845 imports were shown as 845 inbound,
// 845 outbound and a volume of 1723 for 878 imports.
test("imports inside one component count once and are neither inbound nor outbound", () => {
  const data: AtlasData = {
    components: [component("shell"), component("snapshot")], modules: [],
    currents: [route("shell", "shell", 845), route("shell", "snapshot", 33)],
    partial_scope: false, capped_evidence: false, total_violations: null, total_gaps: null, total_window_violations: null,
  };
  const groups = groupsFor(data);
  const shell = groups.get("shell")!;
  assert.deepEqual(shell.internal.map(r => r.count), [845]);
  assert.equal(shell.volume, 878);
  assert.deepEqual(shell.inbound, []);
  assert.deepEqual(shell.outbound.map(r => r.target), ["snapshot"]);
  const snapshot = groups.get("snapshot")!;
  assert.deepEqual(snapshot.internal, []);
  assert.equal(snapshot.volume, 33);
  assert.deepEqual(snapshot.inbound.map(r => r.source), ["shell"]);
});
