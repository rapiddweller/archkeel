import type { FormEvent } from "react";

// Drafts a story, or revises the open one, with the Codex account signed in on this computer.
export function StoryChat({ story, selection, drafting, failure, onOpen, onDraft }: {
  story: string | null;
  selection: string | null;
  drafting: boolean;
  failure: string | null;
  onOpen(): void;
  onDraft(prompt: string): void;
}) {
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    // The textarea is uncontrolled: the form holds the text.
    const text = String(new FormData(event.currentTarget).get("prompt") ?? "").trim();
    if (text) onDraft(text);
  }

  return <details className="story-chat" onToggle={event => { if (event.currentTarget.open) onOpen(); }}>
    <summary>{story ? "Revise story with chat" : selection ? "Explain flow with Codex" : "Draft a story with chat"}</summary>
    <p>Sends your question, relevant symbols and calls, and the story template if present to the Codex account signed in on this computer.
      {story ? " It also sends this checked story and saves the revision as a new story." : ""}</p>
    <form onSubmit={submit}>
      <label>{story ? "What should change?" : "What story should Studio draft?"}
        <textarea name="prompt" required maxLength={2000} rows={3} />
      </label>
      <button disabled={drafting}>Send to Codex</button>
      <p role="status">{drafting ? "Drafting and checking story…" : failure ?? ""}</p>
    </form>
  </details>;
}
