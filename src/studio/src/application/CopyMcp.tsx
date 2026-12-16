import { useState } from "react";

type Tool = "engineering_review" | "findings" | "source" | "story_read" | "relationship_review";

export function CopyMcp({ name, args, label = "Copy MCP call" }: {
  name: Tool;
  args: Record<string, string | boolean | number | undefined>;
  label?: string;
}) {
  const request = JSON.stringify({ name, arguments: args });
  const [result, setResult] = useState<{ request: string; copied: boolean }>();
  async function copy() {
    try {
      await navigator.clipboard.writeText(request);
      setResult({ request, copied: true });
    } catch {
      setResult({ request, copied: false });
    }
  }
  const current = result?.request === request ? result : null;
  return <span className="mcp-copy">
    <button className="studio-control" type="button" onClick={copy} title={request}>
      <svg width="14" height="14" fill="none" stroke="currentColor" strokeWidth="1.6" viewBox="0 0 20 20" aria-hidden="true">
        <rect x="7" y="7" width="10" height="11" rx="2"/><path d="M4 13H3V2h10v2"/>
      </svg> <span aria-live="polite">{current?.copied ? "Copied" : label}</span>
    </button>
    {current && !current.copied && <textarea readOnly aria-label="MCP call" rows={3}
      onFocus={event => event.currentTarget.select()} value={request} />}
  </span>;
}

export function sourceAction(args: {snapshot: string; reference: string; start: number; limit: number}) {
  return <CopyMcp name="source" args={args} label="Copy source call" />;
}
