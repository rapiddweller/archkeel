import { useEffect, useRef, useState, type Ref } from "react";
import type { mountStory } from "./legacy-views.js";

type StoryView = ReturnType<typeof mountStory>;
type ViewError = { text: string; retry?: () => unknown };

export function useLegacyStory(enter: () => void, leave: () => void, initialStory: string | null) {
  const story = useRef<StoryView | null>(null);
  const request = useRef(0);
  const [error, setError] = useState<ViewError | null>(null);

  function showError(reason: unknown, retry?: () => unknown) {
    setError({ text: reason instanceof Error ? reason.message : "The Story request failed.", retry });
  }

  async function open(id: string | null, selection?: string | null) {
    const current = ++request.current;
    setError(null);
    try {
      const { mountStory } = await import("./legacy-views.js");
      if (current !== request.current) return;
      story.current ??= mountStory(() => {
        setError(null);
        enter();
      }, close, showError);
      if (id) await story.current.loadStory(id);
      else await story.current.showStories(selection);
    } catch (reason) {
      if (current === request.current) showError(reason, () => open(id, selection));
    }
  }

  function close() {
    ++request.current;
    story.current?.leave();
    setError(null);
    leave();
  }

  useEffect(() => {
    if (initialStory) void open(initialStory);
  }, [initialStory]);

  return { open, close, error };
}

export function StoryHost({ active }: { active: boolean }) {
  return <main hidden={!active}>
    <header className="heading"><h1 id="view-title">Story library</h1></header>
    <p id="notice" role="status" />
    <div className="workspace">
      <div className="canvas-toolbar"><nav id="breadcrumbs" aria-label="Story path" /></div>
      <div className="body-grid">
        <section className="work-area">
          <div id="viewport" tabIndex={0} aria-label="Scrollable Story">
            <div id="canvas"><div id="cards" /></div>
          </div>
        </section>
        <aside id="details" aria-label="Story evidence" tabIndex={-1} />
      </div>
      <div id="story-controls" aria-label="Story playback" role="group" hidden>
        <div id="story-progress" aria-label="Story steps" /><output id="story-position" />
        <button type="button" id="story-back">← Back</button>
        <button type="button" id="story-play">Play story</button>
        <button type="button" id="story-next">Next →</button>
      </div>
    </div>
  </main>;
}

export function RulesHost({ available, panel }: { available: boolean; panel: Ref<HTMLDetailsElement> }) {
  const [error, setError] = useState<string | null>(null);
  async function load() {
    setError(null);
    try {
      const { showRules } = await import("./legacy-views.js");
      await showRules();
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "The Rules request failed.");
    }
  }

  return <details id="rule-verdicts" ref={panel} hidden={!available} onToggle={event => {
    if (event.currentTarget.open && available) void load();
  }}>
    <summary>Rules</summary>
    <div className="rule-panel">
      {error ? <p role="alert">{error} <button type="button" onClick={load}>Retry</button></p> : null}
      <p id="rule-summary" role="status" />
      <ul id="rule-rows" />
      <div id="rule-more" />
    </div>
  </details>;
}
