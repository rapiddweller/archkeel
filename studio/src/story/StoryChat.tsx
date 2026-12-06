import { useState, type FormEvent } from "react";

// Drafts a story, or revises the open one, with the Codex account signed in on this computer.
export function StoryChat({ story, selection, onOpen, onDraft }: {
  story: string | null;
  selection: string | null;
  onOpen(): void;
  onDraft(prompt: string): Promise<string | undefined>;
}) {
  const [status, setStatus] = useState("");
  const [sending, setSending] = useState(false);

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    // The textarea is uncontrolled: the form holds the text.
    const text = String(new FormData(event.currentTarget).get("prompt") ?? "").trim();
    if (!text) return;
    setSending(true);
    setStatus("Drafting and checking story…");
    try {
      const error = await onDraft(text);
      if (error !== undefined) setStatus(error);
    } finally {
      setSending(false);
    }
  }

  return <details className="story-chat" onToggle={event => { if (event.currentTarget.open) onOpen(); }}>
    <summary>{story ? "Revise story with chat" : selection ? "Explain flow with Codex" : "Draft a story with chat"}</summary>
    <p>Sends your question, relevant symbols and calls, and the story template if present to the Codex account signed in on this computer.
      {story ? " It also sends this checked story and saves the revision as a new story." : ""}</p>
    <form onSubmit={event => void submit(event)}>
      <label>{story ? "What should change?" : "What story should Studio draft?"}
        <textarea name="prompt" required maxLength={2000} rows={3} />
      </label>
      <button disabled={sending}>Send to Codex</button>
      <p role="status">{status}</p>
    </form>
  </details>;
}
