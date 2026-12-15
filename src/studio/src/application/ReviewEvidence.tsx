import { useState } from "react";
import type { ArtifactKind, StudioItem } from "../model/studio-model.js";
import { SourcePane } from "./SourceCompare.js";
import "./review-evidence.css";

const results = new Map([
  ["Survived", "Survived"], ["NoCoverage", "No coverage"], ["Killed", "Killed"],
  ["CompileError", "Compile error"], ["RuntimeError", "Runtime error"], ["Timeout", "Timeout"],
  ["Ignored", "Ignored"], ["Pending", "Pending"],
]);

// Read only the fields displayed from the selected file in a Stryker JSON report.
function mutations(report: unknown, path: string) {
  if (!report || typeof report !== "object" || !("schemaVersion" in report) ||
      typeof report.schemaVersion !== "string" || !/^[12](?:\.(?:0|[1-9]\d*)){0,2}$/.test(report.schemaVersion) ||
      !("files" in report) || !report.files || typeof report.files !== "object" || Array.isArray(report.files)) {
    throw new Error("Invalid report");
  }
  const file = Object.entries(report.files).find(([key]) => key === path);
  if (!file) return null;
  const entry: unknown = file[1];
  if (!entry || typeof entry !== "object" || !("mutants" in entry) || !Array.isArray(entry.mutants)) {
    throw new Error("Invalid file");
  }
  const rows = new Map<string, number>();
  const items: readonly unknown[] = entry.mutants;
  for (const mutant of items) {
    if (!mutant || typeof mutant !== "object" || !("status" in mutant) ||
        typeof mutant.status !== "string" || !results.has(mutant.status)) throw new Error("Invalid status");
    rows.set(mutant.status, (rows.get(mutant.status) ?? 0) + 1);
  }
  return rows;
}

type ReportState =
  | { kind: "empty" | "loading" | "tooLarge" | "invalid" }
  | { kind: "loaded"; rows: ReturnType<typeof mutations> };

function MutationResults({ path }: { path: string }) {
  const [report, setReport] = useState<ReportState>({ kind: "empty" });
  async function read(file: File) {
    if (file.size > 20 * 1024 * 1024) {
      setReport({ kind: "tooLarge" });
      return;
    }
    setReport({ kind: "loading" });
    try {
      setReport({ kind: "loaded", rows: mutations(JSON.parse(await file.text()), path) });
    } catch {
      setReport({ kind: "invalid" });
    }
  }
  return <section className="review-mutants">
    <label>Mutation results · Stryker JSON
      <input type="file" accept=".json,application/json" disabled={report.kind === "loading"} onChange={event => {
        const file = event.currentTarget.files?.[0];
        if (file) void read(file);
      }} />
    </label>
    <p>File scope · <code>{path}</code> · report revision unverified</p>
    {report.kind === "empty" && <p>No report selected. Test outcomes are unknown.</p>}
    {report.kind === "loading" && <p role="status">Reading report…</p>}
    {report.kind === "tooLarge" && <p role="alert">The report exceeds the 20 MiB limit.</p>}
    {report.kind === "invalid" && <p role="alert">Invalid or unsupported Stryker report. Test outcomes are unknown.</p>}
    {report.kind === "loaded" && (report.rows === null
      ? <p role="status">No exact path in this report. Test outcomes are unknown.</p>
      : !report.rows.size ? <p>No mutations reported for this file.</p>
      : <><ul>{[...report.rows].map(([status, count]) =>
        <li key={status} data-status={status}>{results.get(status)} <strong>{count}</strong></li>)}</ul>
        <p>Check surviving mutants for equivalent behavior. For uncovered mutants, check which test reaches that line.</p></>)}
  </section>;
}

export function ReviewEvidence({ snapshot, artifact }: { snapshot: string; artifact: ArtifactKind }) {
  const [item, select] = useState<StudioItem | null>(null);
  const paths = new Set(item?.declaration_evidence?.map(site => site.path));
  const path = paths.size ? (paths.size === 1 ? item?.declaration_evidence?.[0].path : null) : item?.path;
  return <section className="review-evidence" aria-label="Test and documentation evidence">
    <p>Search for the implementation. Compare its callers with excerpts from the same revision.
      Local inputs stay in this tab and clear when you switch definitions or leave. Studio runs no tests.</p>
    <div className="compare-panes">
      <SourcePane key={snapshot} side="Code" snapshot={snapshot} artifact={artifact} onSelect={select} />
      <section key={item?.id} className="review-excerpts">
        <h3>Q23 · Test effectiveness</h3>
        <label>Which assertion detects a change in behavior?
          <textarea aria-label="Test assertion" rows={4} disabled={!item} spellCheck={false}
            placeholder="Paste a test reference and its assertion…" />
        </label>
        {path ? <MutationResults path={path} /> : <p>Choose one file with a unique source path to inspect mutation results.</p>}
        <h3>Q24 · Documentation drift</h3>
        <label>Do the arguments, return value and errors match the caller?
          <textarea aria-label="Documentation claim" rows={4} disabled={!item} spellCheck={false}
            placeholder="Paste the documentation reference and example…" />
        </label>
        <p>Excerpts are reviewer input. A reference alone cannot establish a test result or a contradiction.</p>
      </section>
    </div>
  </section>;
}
