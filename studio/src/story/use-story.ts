import { useEffect, useState } from "react";
import { SOURCE_LINES, type SourcePage } from "../inspector/SourceExcerpt.js";
import { draftStory, fetchSource, fetchStories, fetchStory } from "../api/studio-api.js";
import type { CheckedStory, StorySummary } from "../model/story-model.js";

const stepDelay = 4400;

interface StoryError {
  /** A new id for each error, so a repeated message shows again. */
  id: number;
  text: string;
  retry?: () => void;
}

type StoryScreen =
  | { kind: "library"; stories: readonly StorySummary[] }
  | { kind: "story"; story: CheckedStory; index: number; source: { reference: string; page: SourcePage } | null };

export interface Story {
  /** Null while no Story view is open. */
  screen: StoryScreen | null;
  error: StoryError | null;
  playing: boolean;
  /** The element that a drafted story explains, or null. */
  context: string | null;
  /** True while a draft is requested, and the reason the last draft failed, if it did. */
  drafting: boolean;
  draftFailure: string | null;
  openLibrary(selection?: string | null): void;
  loadStory(id: string): void;
  go(index: number): void;
  stop(): void;
  togglePlay(): void;
  showSource(reference: string, start?: number): void;
  closeSource(): void;
  close(): void;
  draft(prompt: string, story: string | null): void;
}

// The one request in flight. A new intent, a step or a close replaces it, and the effect drops the old reply.
type Intent =
  | { kind: "library"; selection?: string | null }
  | { kind: "story"; id: string }
  | { kind: "source"; reference: string; start?: number; snapshot?: string }
  | { kind: "draft"; body: { prompt: string; element?: string; story?: string } };

// The address keeps the open story, so a reload opens it again.
function setStoryLink(id: string | null) {
  const url = new URL(location.href);
  if (id) url.searchParams.set("story", id);
  else url.searchParams.delete("story");
  if (url.href !== location.href) history.replaceState(null, "", url);
}

export function useStory(initialStory: string | null): Story {
  const [screen, setScreen] = useState<StoryScreen | null>(null);
  const [error, setError] = useState<StoryError | null>(null);
  const [playing, setPlaying] = useState(false);
  const [context, setContext] = useState<string | null>(null);
  const [intent, setIntent] = useState<Intent | null>(null);
  const [draftFailure, setDraftFailure] = useState<string | null>(null);

  function ask(next: Intent) {
    setPlaying(false);
    setIntent(next);
  }

  function openStory(story: CheckedStory) {
    setPlaying(false);
    setError(null);
    setDraftFailure(null);
    setStoryLink(story.id);
    setScreen({ kind: "story", story, index: 0, source: null });
    setIntent(null);
  }

  useEffect(() => {
    if (!intent) return;
    let active = true;
    async function run(current: Intent) {
      try {
        switch (current.kind) {
          case "library": {
            const stories = await fetchStories();
            if (!active) return;
            if (current.selection !== undefined) setContext(current.selection);
            setError(null);
            setStoryLink(null);
            setScreen({ kind: "library", stories });
            break;
          }
          case "story":
            openStoryIf(await fetchStory(current.id));
            return;
          case "source": {
            if (!current.snapshot) throw new Error("Unknown: this story has no published snapshot for source.");
            const page = await fetchSource(current.reference, SOURCE_LINES, current.start, current.snapshot);
            if (!active) return;
            setError(null);
            setScreen(open => open?.kind === "story" ? { ...open, source: { reference: current.reference, page } } : open);
            break;
          }
          case "draft":
            openStoryIf(await draftStory(current.body));
            return;
        }
        setIntent(null);
      } catch (reason) {
        if (!active) return;
        const text = reason instanceof Error ? reason.message : "The Story request failed.";
        if (current.kind === "draft") setDraftFailure(text);
        else setError(previous => ({
          id: (previous?.id ?? 0) + 1, text,
          retry: current.kind === "source" ? undefined : () => ask({ ...current }),
        }));
        setIntent(null);
      }
    }
    function openStoryIf(story: CheckedStory) {
      if (active) openStory(story);
    }
    void run(intent);
    return () => { active = false; };
  }, [intent]);

  function go(index: number) {
    setIntent(null);
    setScreen(current => current?.kind === "story" && index >= 0 && index < current.story.steps.length
      ? { ...current, index, source: null } : current);
  }

  useEffect(() => {
    if (!playing || screen?.kind !== "story" || screen.source) return;
    if (screen.index + 1 >= screen.story.steps.length) {
      setPlaying(false);
      return;
    }
    const timer = setTimeout(() => go(screen.index + 1), stepDelay);
    return () => clearTimeout(timer);
  }, [playing, screen]);

  useEffect(() => {
    if (initialStory) setIntent({ kind: "story", id: initialStory });
  }, [initialStory]);

  return {
    screen, error, playing, context, drafting: intent?.kind === "draft", draftFailure,
    openLibrary: selection => ask({ kind: "library", selection }),
    loadStory: id => ask({ kind: "story", id }),
    go,
    stop: () => setPlaying(false),
    togglePlay() {
      if (playing) setPlaying(false);
      else if (screen?.kind === "story" && screen.story.steps.length >= 2) {
        if (screen.index + 1 === screen.story.steps.length) go(0);
        setPlaying(true);
      }
    },
    showSource: (reference, start) => ask({ kind: "source", reference, start, snapshot: screen?.kind === "story" ? screen.story.snapshot : undefined }),
    closeSource() {
      setIntent(null);
      setScreen(current => current?.kind === "story" ? { ...current, source: null } : current);
    },
    close() {
      setIntent(null);
      setPlaying(false);
      setScreen(null);
      setError(null);
      setStoryLink(null);
    },
    draft(prompt, story) {
      setDraftFailure(null);
      const body: { prompt: string; element?: string; story?: string } = { prompt };
      if (context) body.element = context;
      if (story) body.story = story;
      ask({ kind: "draft", body });
    },
  };
}
