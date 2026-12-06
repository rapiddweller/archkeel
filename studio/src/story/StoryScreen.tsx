import { useEffect, useRef } from "react";
import { BrokenPath } from "../inspector/BrokenPath.js";
import { paddedLabel, SourceExcerpt } from "../inspector/SourceExcerpt.js";
import { proofClass, storyStatus } from "./proof.js";
import { StepDetails } from "./StepDetails.js";
import { StoryBoard } from "./StoryBoard.js";
import { StoryChat } from "./StoryChat.js";
import type { Story } from "./use-story.js";

function Heading({ kind, title }: { kind: string; title: string }) {
  return <>
    <p className="meta">{kind}</p>
    <h2 title={title}><BrokenPath text={title} /></h2>
  </>;
}

// The Space and arrow keys play and step the open story, unless the person types or presses a control.
function useStoryKeys(story: Story, active: boolean) {
  useEffect(() => {
    if (!active) return;
    function onKey(event: KeyboardEvent) {
      const { target } = event;
      if (!(target instanceof Element) || target.closest("input, textarea, select, [contenteditable]")) return;
      const { screen } = story;
      if (screen?.kind !== "story") return;
      if (event.key === " " && !target.closest("button, a, summary")) {
        event.preventDefault();
        story.togglePlay();
      } else if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
        event.preventDefault();
        story.stop();
        story.go(screen.index + (event.key === "ArrowRight" ? 1 : -1));
      }
    }
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [story, active]);
}

export function StoryScreen({ story }: { story: Story }) {
  const { screen, error, playing, context } = story;
  const viewport = useRef<HTMLDivElement>(null);
  const details = useRef<HTMLElement>(null);
  const board = screen?.kind === "story" && screen.source === null && screen.story.steps.length > 0 ? screen : null;
  useStoryKeys(story, board !== null);
  useEffect(() => { viewport.current?.scrollTo(0, 0); }, [screen?.kind === "story" ? screen.story.id : screen?.kind]);

  const open = screen?.kind === "story" ? screen : null;
  const steps = open?.story.steps ?? [];
  const step = board ? steps[board.index] : null;
  const chat = <StoryChat key={`${open?.story.id}:${open?.index}`} story={open?.story.id ?? null} selection={context}
    drafting={story.drafting} failure={story.draftFailure}
    onOpen={story.stop} onDraft={prompt => story.draft(prompt, open?.story.id ?? null)} />;

  return <main hidden={screen === null}>
    <header className="heading">
      <h1 id="view-title">{open ? open.story.title : "Story library"}</h1>
    </header>
    <p id="notice" key={error?.id} role="status">
      {error && <><span>{error.text}</span>{error.retry && <> <button type="button" onClick={error.retry}>Retry</button></>}</>}
    </p>
    <div className="workspace">
      <div className="canvas-toolbar">
        <nav id="breadcrumbs" aria-label="Story path">
          {screen && <button type="button" onClick={open?.source ? story.closeSource : () => story.openLibrary()}>
            {open?.source ? "Story" : "Stories"}</button>}
          {open && !open.source && <>
            <span className="muted">/</span><strong>{open.story.title}</strong>
            <span className="story-status">{storyStatus(steps, open.index)}</span>
          </>}
          {open?.source && <><span className="muted">/</span><strong>Source</strong></>}
        </nav>
      </div>
      <div className="body-grid">
        <section className="work-area">
          <div id="viewport" tabIndex={0} aria-label="Scrollable Story" ref={viewport}>
            <div id="canvas"><div id="cards">
              {screen?.kind === "library" && <section className="story-library">
                {screen.stories.length === 0
                  ? <p>No saved stories. Draft one with chat, or follow a call from Architecture.</p>
                  : screen.stories.map(item => <button key={item.id} type="button" className="detail-btn"
                    onClick={() => story.loadStory(item.id)}>{item.title ?? item.id}</button>)}
              </section>}
              {open?.source && <article className="source">
                <SourceExcerpt excerpt={open.source.page} label={paddedLabel}
                  onPage={start => story.showSource(open.source?.reference ?? "", start)} />
              </article>}
              {board && <StoryBoard story={board.story} index={board.index} viewport={viewport} details={details}
                onGo={index => { story.stop(); story.go(index); }} />}
              {open && steps.length === 0 && <p>This story has no steps.</p>}
            </div></div>
          </div>
        </section>
        <aside id="details" aria-label="Story evidence" tabIndex={-1} ref={details}>
          {screen?.kind === "library" && <><Heading kind="Story" title="Story library" />{chat}</>}
          {step && board && <>
            <Heading kind={`Step ${board.index + 1} / ${steps.length}`} title={step.title ?? step.function ?? step.node} />
            <StepDetails step={step} first={board.index === 0}
              onSource={reference => story.showSource(reference)} />
            {chat}
          </>}
          {open?.source && <>
            <Heading kind="Source" title={open.source.page.path} />
            <p>Lines from the indexed source reference.</p>
            <button type="button" className="detail-btn" onClick={story.closeSource}>Back to Story</button>
          </>}
        </aside>
      </div>
      <div id="story-controls" aria-label="Story playback" role="group" hidden={board === null}>
        <div id="story-progress" aria-label="Story steps">
          {steps.map((item, position) => {
            const label = `Step ${position + 1} · ${item.title ?? item.function ?? item.node}`;
            return <button key={position} type="button" title={label} aria-label={label}
              aria-current={board && position === board.index ? "step" : undefined}
              className={board && position < board.index ? proofClass(item.status) : undefined}
              onClick={() => { story.stop(); story.go(position); }} />;
          })}
        </div>
        <output id="story-position">{board ? `Step ${board.index + 1} / ${steps.length}` : ""}</output>
        <button type="button" id="story-back" disabled={board?.index === 0}
          onClick={() => { story.stop(); story.go((board?.index ?? 0) - 1); }}>← Back</button>
        <button type="button" id="story-play" disabled={steps.length < 2} onClick={story.togglePlay}>
          {playing ? "Pause" : "Play story"}</button>
        <button type="button" id="story-next" disabled={board === null || board.index + 1 >= steps.length}
          onClick={() => { story.stop(); story.go((board?.index ?? 0) + 1); }}>Next →</button>
      </div>
    </div>
  </main>;
}
