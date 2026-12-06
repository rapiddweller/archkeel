import { useEffect, useRef, useState } from "react";
import { SOURCE_LINES, type SourcePage } from "../inspector/SourceExcerpt.js";
import { draftStory, fetchSource, fetchStories, fetchStory } from "../studio-api.js";
import type { CheckedStory, StorySummary } from "../story-model.js";

const stepDelay = 4400;

export interface StoryError {
  /** A new id for each error, so a repeated message shows again. */
  id: number;
  text: string;
  retry?: () => void;
}

export type StoryScreen =
  | { kind: "library"; stories: readonly StorySummary[] }
  | { kind: "story"; story: CheckedStory; index: number; source: { reference: string; page: SourcePage } | null };

export interface Story {
  /** Null while no Story view is open. */
  screen: StoryScreen | null;
  error: StoryError | null;
  playing: boolean;
  /** The element that a drafted story explains, or null. */
  context: string | null;
  openLibrary(selection?: string | null): Promise<void>;
  loadStory(id: string): Promise<void>;
  go(index: number): void;
  stop(): void;
  togglePlay(): void;
  showSource(reference: string, start?: number): Promise<void>;
  closeSource(): void;
  close(): void;
  /** Resolves to an error text, or nothing when the draft opened as a story. */
  draft(prompt: string, story: string | null): Promise<string | undefined>;
}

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
  // A reply that arrives after a newer request began must not change the view.
  const request = useRef(0);
  const errors = useRef(0);

  function fail(reason: unknown, retry?: () => void) {
    setError({ id: ++errors.current, text: reason instanceof Error ? reason.message : "The Story request failed.", retry });
  }

  function openStory(story: CheckedStory) {
    ++request.current;
    setPlaying(false);
    setError(null);
    setStoryLink(story.id);
    setScreen({ kind: "story", story, index: 0, source: null });
  }

  async function loadStory(id: string) {
    const token = ++request.current;
    setPlaying(false);
    let story;
    try { story = await fetchStory(id); }
    catch (reason) { if (token === request.current) fail(reason, () => void loadStory(id)); return; }
    if (token === request.current) openStory(story);
  }

  async function openLibrary(selection?: string | null) {
    const token = ++request.current;
    setPlaying(false);
    let stories;
    try { stories = await fetchStories(); }
    catch (reason) { if (token === request.current) fail(reason, () => void openLibrary(selection)); return; }
    if (token !== request.current) return;
    ++request.current;
    if (selection !== undefined) setContext(selection);
    setError(null);
    setStoryLink(null);
    setScreen({ kind: "library", stories });
  }

  function go(index: number) {
    ++request.current;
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
    if (initialStory) void loadStory(initialStory);
  }, [initialStory]);

  return {
    screen, error, playing, context, openLibrary, loadStory, go,
    stop: () => setPlaying(false),
    togglePlay() {
      if (playing) setPlaying(false);
      else if (screen?.kind === "story" && screen.story.steps.length >= 2) {
        if (screen.index + 1 === screen.story.steps.length) go(0);
        setPlaying(true);
      }
    },
    async showSource(reference, start) {
      const token = ++request.current;
      setPlaying(false);
      try {
        const page = await fetchSource(reference, SOURCE_LINES, start);
        if (token !== request.current) return;
        setError(null);
        setScreen(current => current?.kind === "story" ? { ...current, source: { reference, page } } : current);
      } catch (reason) {
        fail(reason);
      }
    },
    closeSource() {
      ++request.current;
      setScreen(current => current?.kind === "story" ? { ...current, source: null } : current);
    },
    close() {
      ++request.current;
      setPlaying(false);
      setScreen(null);
      setError(null);
      setStoryLink(null);
    },
    async draft(prompt, story) {
      const token = request.current;
      try {
        const body: { prompt: string; element?: string; story?: string } = { prompt };
        if (context) body.element = context;
        if (story) body.story = story;
        const result = await draftStory(body);
        if (request.current === token) openStory(result);
      } catch (reason) {
        return reason instanceof Error ? reason.message : "Story drafting failed.";
      }
    },
  };
}
