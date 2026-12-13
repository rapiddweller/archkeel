import type { ReactNode } from "react";
import { BrokenPath } from "../inspector/BrokenPath.js";
import { proofClass, proofMark, observed, stepName, stepProof, storyDirection, systemLabel, transitionLabel } from "./proof.js";
import type { StoryExternal, StorySite, StoryStep } from "../model/story-model.js";

function Box({ title, className = "", children }: { title: string; className?: string; children: ReactNode }) {
  return <section className={`story-box ${className}`}><h3>{title}</h3>{children}</section>;
}

function Proof({ status }: { status: string }) {
  const [mark, name] = proofMark(status);
  return <span className={`story-proof ${proofClass(status)}`}>{mark} {name}</span>;
}

function SourceSite({ site, onSource }: { site?: StorySite | null; onSource?(reference: string): void }) {
  const path = site?.path ?? site?.file;
  if (!site || !path) return <p className="meta">No indexed source location.</p>;
  const text = site.line ? `${path}:${site.line}` : path;
  const { reference } = site;
  return reference && onSource
    ? <button type="button" className="detail-btn" title={text} onClick={() => onSource(reference)}><BrokenPath text={text} /></button>
    : <p className="meta" title={text}><BrokenPath text={text} /></p>;
}

export function StoryCaption({ step, index }: { step: StoryStep; index: number }) {
  const transition = transitionLabel(step.transition);
  return <section className="story-caption" aria-live="polite">
    <div>
      <h2>{step.title ?? stepName(step)}</h2>
      <div className="story-location">
        {step.title && <strong>{stepName(step)}</strong>}
        <SourceSite site={step.defined_at} />
      </div>
    </div>
    <div>
      {transition && <strong>Boundary · {transition} </strong>}
      <Proof status={stepProof(step, index)} />
      {step.reason && <p>{step.reason}</p>}
    </div>
  </section>;
}

function Meta({ text, className = "meta", title }: { text: string; className?: string; title?: string }) {
  return <p className={className} title={title}>{title === undefined ? text : <BrokenPath text={text} />}</p>;
}

function Calls({ step, first, onSource }: { step: StoryStep; first: boolean; onSource(reference: string): void }) {
  const calls = step.calls ?? [];
  if (!calls.length) {
    // Only a call step needs a call relation. A claim or a transition step does not.
    const callStep = !step.transition || step.transition === "call" || step.transition === "return";
    return !first && callStep
      ? <Box title="Recorded calls"><p className="unknown">No checked call relation is available for this step.</p></Box> : null;
  }
  return <Box title="Recorded calls">
    {calls.map(call => <div key={call.id}>
      <p>{call.expression ?? "Recorded call"}</p>
      {call.fact_id && <Meta text={`Call ID: ${call.fact_id}`} title={`Call ID: ${call.fact_id}`} />}
      <Meta text={`Relation ID: ${call.id}`} title={`Relation ID: ${call.id}`} />
      {call.provenance && <p className="meta">Provenance: {typeof call.provenance === "object"
        ? `${call.provenance.document} · ${call.provenance.declaration_id}` : call.provenance}</p>}
      {call.evidence_class && <p className="meta">Evidence class: {call.evidence_class}</p>}
      {call.source_file?.kind === "observed"
        ? <Meta text={`Source file ID: ${call.source_file.id}`} title={`Source file ID: ${call.source_file.id}`} />
        : <p className="unknown">Source file: {call.source_file?.kind === "not_observed" ? "not observed"
          : call.source_file?.kind === "ambiguous" ? "ambiguous" : "unavailable"}</p>}
      {call.binding_import_id !== undefined && <Meta text={`Binding import ID: ${call.binding_import_id ?? "none recorded"}`}
        title={`Binding import ID: ${call.binding_import_id ?? "none recorded"}`} />}
      {call.candidate_count != null && <p className="meta">{call.candidate_count} candidates</p>}
      {call.candidates_truncated !== undefined && <p className={call.candidates_truncated ? "unknown" : "meta"}>
        Candidates truncated: {call.candidates_truncated ? "yes" : "no"}</p>}
      {(call.evidence ?? []).map((site, index) => <SourceSite key={index} site={site} onSource={onSource} />)}
    </div>)}
  </Box>;
}

function External({ system, onSource }: { system: StoryExternal; onSource(reference: string): void }) {
  const hasCall = observed(system);
  return <>
    <p>{systemLabel(system)}{hasCall ? " · Static call" : system.status === "claim" ? " · Claim" : " · Unknown"}</p>
    {system.status === "claim" && system.direction && <p className="meta">{storyDirection(system)}</p>}
    <p className="meta">{system.reason ?? "Runtime use is not verified."}</p>
    {hasCall && system.evidence.map((site, index) => <SourceSite key={index} site={site} onSource={onSource} />)}
    {hasCall && system.direction_evidence?.length ? <>
      <p className="meta">{storyDirection(system)}</p>
      <p className="meta">{system.direction_reason ?? "Static evidence; runtime execution is not verified."}</p>
      {system.direction_evidence.map((site, index) => <SourceSite key={index} site={site} onSource={onSource} />)}
    </> : null}
  </>;
}

export function StepDetails({ step, index, onSource }: { step: StoryStep; index: number; onSource(reference: string): void }) {
  return <>
    {step.note && <Box title="Story · Author claim"><p>{step.note}</p></Box>}
    <Box title="Evidence">
      <Proof status={stepProof(step, index)} />
      <p className="story-symbol" title={step.node}><BrokenPath text={step.node} /></p>
      {step.reason && <p>{step.reason}</p>}
      {step.defined_at && <SourceSite site={step.defined_at} onSource={onSource} />}
      {(step.evidence ?? []).map((site, index) => <SourceSite key={index} site={site} onSource={onSource} />)}
    </Box>
    <Calls step={step} first={index === 0} onSource={onSource} />
    {step.external?.length ? <Box title="External systems">
      {step.external.map((system, index) => <External key={index} system={system} onSource={onSource} />)}
    </Box> : null}
    {step.question && <Box title="Question for the architect · Claim" className="question"><p>{step.question}</p></Box>}
  </>;
}
