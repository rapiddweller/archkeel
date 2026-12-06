import { Fragment, useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { Inspector } from "../inspector/index.js";
import { Whiteboard } from "../whiteboard/index.js";
import { fetchArtifact } from "../studio-api.js";
import type { StudioArtifact, StudioItem } from "../studio-model.js";
import { RulesHost, StoryHost, useLegacyStory } from "./LegacyViews.js";
import { Search } from "./Search.js";
import { canOpenScope, facetRefusal, facets } from "./workspace-state.js";
import { useWorkspace } from "./workspace.js";

type ArtifactRequest =
  | { status: "loading" }
  | { status: "ready"; artifact: StudioArtifact }
  | { status: "error"; message: string };

export function App() {
  const [request, setRequest] = useState<ArtifactRequest>({ status: "loading" });

  useEffect(() => {
    if (request.status !== "loading") return;
    let active = true;
    void fetchArtifact().then(
      artifact => { if (active) setRequest({ status: "ready", artifact }); },
      (error: unknown) => {
        if (active) setRequest({
          status: "error", message: error instanceof Error ? error.message : "The artifact request failed.",
        });
      },
    );
    return () => { active = false; };
  }, [request]);

  if (request.status === "ready") return <Studio artifact={request.artifact} />;
  return <main>
    <h1>ArchKeel Explorer</h1>
    {request.status === "loading" ? <p role="status">Loading artifact…</p>
      : <p role="alert">{request.message} <button type="button" onClick={() => setRequest({ status: "loading" })}>Retry</button></p>}
  </main>;
}

function Studio({ artifact }: { artifact: StudioArtifact }) {
  const target = artifact.kind === "target";
  const [initialStory] = useState(() => target ? null : new URLSearchParams(location.search).get("story"));
  const [showArchitecture, setShowArchitecture] = useState(initialStory === null);
  const [storyActive, setStoryActive] = useState(false);
  const [dark, setDark] = useState(document.documentElement.dataset.theme === "dark");
  const [detailsOpen, setDetailsOpen] = useState(false);
  const details = useRef<HTMLElement>(null);
  const rules = useRef<HTMLDetailsElement>(null);
  const workspace = useWorkspace(artifact.kind, showArchitecture && !storyActive);
  const story = useLegacyStory(
    () => {
      if (rules.current) rules.current.open = false;
      flushSync(() => setStoryActive(true));
    },
    () => {
      setStoryActive(false);
      setShowArchitecture(true);
    },
    initialStory,
  );
  const { response, scope, status, error, facet, selection, edge, bundle } = workspace;
  const current = scope.at(-1);
  const coverage = response?.coverage;
  const observedOnly = coverage?.observed_only === true;
  const verified = artifact.kind === "verification" && !observedOnly;
  const revision = artifact.contract_revision?.replace(/^[a-z0-9]+:/, "").slice(0, 8);
  const incomplete = !target && response && (coverage?.complete !== true || coverage.truncated === true);
  const scopeState = status === "ready" ? "complete" : status === "error" ? "partial" : "loading";
  const children = [...(response?.groups ?? []), ...(response?.items ?? [])]
    .filter(item => item.parent === current?.id && canOpenScope(item));

  function open(item: StudioItem) {
    workspace.open(item);
    if (!canOpenScope(item)) setDetailsOpen(true);
  }

  function changeTheme() {
    document.documentElement.dataset.theme = dark ? "light" : "dark";
    setDark(!dark);
  }

  return <>
    <header className="bar">
      <strong>ArchKeel <span>/</span> Explorer</strong>
      <nav aria-label="Views">
        <button type="button" id="map" aria-pressed={!storyActive} onClick={() => {
          story.close();
          if (rules.current) rules.current.open = false;
          workspace.up(0);
        }}>Architecture</button>
        <button type="button" id="story" hidden={target} aria-pressed={storyActive}
          onClick={() => void story.open(null, storyActive ? undefined : selection?.id ?? null)}>Story</button>
        <a id="native-report" href="/report" hidden={!verified}>Native report</a>
        <RulesHost available={verified} panel={rules} />
        <button type="button" id="theme" onClick={changeTheme}
          aria-label={dark ? "Switch to light theme" : "Switch to dark theme"}>{dark ? "☼" : "☾"}</button>
      </nav>
    </header>
    <main className="studio-main" hidden={storyActive}>
      <header className="heading">
        <h1>Architecture whiteboard</h1>
        <p id="overview">{artifact.kind === "discovery" ? "Discovery · Observed structure"
          : verified ? "Verification" : null}</p>
        <span className="arrow-key">Importer → imported module · Caller → callee</span>
      </header>
      <p id="artifact-banner" role="note" hidden={!target}>Target architecture - {revision ? `contract revision ${revision} - ` : ""}no source verification</p>
      <p id="architecture-notice" role="status" data-scope-state={scopeState}>
        {showArchitecture && status === "loading" ? "Loading scope…" : null}
        {error ? <>{error} <button type="button" onClick={workspace.retry}>Retry</button></> : null}
        {incomplete ? " Snapshot coverage incomplete or unknown; connections may be missing." : null}
        {response?.scope_truncated && response.module_total != null
          ? ` ${response.module_total.toLocaleString()} indexed modules · Search this scope to find any module.` : null}
      </p>
      {story.error ? <p id="story-startup-error" role="alert">{story.error.text} {story.error.retry ?
        <button type="button" onClick={() => void story.error?.retry?.()}>Retry Story</button> : null}</p> : null}
      <div className="workspace studio-workspace">
        <nav id="scope-breadcrumbs" aria-label="Current scope">
          {scope.map((item, index) => <Fragment key={item.id}>
            {index ? <span className="muted" aria-hidden="true">/</span> : null}
            {index === scope.length - 1
              ? <strong aria-current="page">{item.display_name ?? item.name}</strong>
              : <button type="button" onClick={() => workspace.up(index)}>{item.display_name ?? item.name}</button>}
          </Fragment>)}
        </nav>
        <div className="studio-toolbar">
          <div id="map-facets" role="group" aria-label="Relations shown on the map">
            {facets.map(({ id, label }) => {
              const refusal = facetRefusal(id, artifact.kind, observedOnly);
              return <button type="button" key={id} data-facet={id} aria-pressed={facet === id}
                title={refusal ?? (id === "diff" ? "Diff is shown in the Native report" : `Show ${label.toLowerCase()} relations`)}
                disabled={refusal !== null} onClick={() => {
                  if (id === "diff") location.assign("/report");
                  else workspace.setFacet(id);
                }}>{label}</button>;
            })}
          </div>
          <Search key={response?.parent} parent={response?.scope_truncated ? response.parent : undefined}
            onOpen={open} onSelect={item => { workspace.select(item); setDetailsOpen(true); }} />
          {children.length ? <details className="scope-children">
            <summary>Open scope</summary>
            <ul>{children.map(item => <li key={item.id}>
              <button type="button" onClick={() => workspace.open(item)}>{item.display_name ?? item.name}</button>
            </li>)}</ul>
          </details> : null}
          <button type="button" id="inspector-toggle" aria-controls="selection-details" aria-pressed={detailsOpen}
            onClick={() => {
              flushSync(() => setDetailsOpen(!detailsOpen));
              if (!detailsOpen) details.current?.focus({ preventScroll: true });
            }}>Details</button>
        </div>
        <div className="studio-work-area" onKeyDown={event => {
          if (event.key === "Escape" && scope.length > 1) workspace.up(scope.length - 2);
        }}>
          <section aria-label="Architecture diagram" className="studio-whiteboard" aria-busy={status === "loading"}>
            {response ? <Whiteboard key={`${response.snapshot}:${response.parent}`} response={response}
              artifact={artifact.kind} facet={facet} selectedId={selection?.id ?? null}
              onSelect={workspace.select} onOpen={open}
              onSelectEdge={edge => { workspace.selectEdge(edge); setDetailsOpen(true); }}
              onSelectBundle={next => { workspace.selectBundle(next); setDetailsOpen(true); }} /> : null}
          </section>
          <aside id="selection-details" aria-label="Selection details" tabIndex={-1} ref={details} hidden={!detailsOpen}>
            {response && detailsOpen ? <Inspector item={selection} edge={edge} bundle={bundle} artifact={artifact.kind}
              response={response} onOpen={open} onSelect={workspace.select} /> : null}
          </aside>
        </div>
      </div>
    </main>
    <StoryHost active={storyActive} />
  </>;
}
