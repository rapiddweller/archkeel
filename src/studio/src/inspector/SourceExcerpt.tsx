import { useMemo, type ReactNode } from "react";
import { sourceTokens } from "./source-syntax.js";
import type { fetchSource } from "../api/studio-api.js";

export type SourcePage = Awaited<ReturnType<typeof fetchSource>>;
export const SOURCE_LINES = 32;

// The two views number their lines in different, pinned formats, so the caller gives the row label.
export const colonLabel = (number: number) => `${number}: `;
export const paddedLabel = (number: number) => `${String(number).padStart(4)}  `;

export function SourceExcerpt({ excerpt, label, busy = false, onPage, language }: {
  excerpt: SourcePage; language?: string | null; label(number: number): string; busy?: boolean; onPage(start: number): void;
}) {
  const { start, lines, line, truncated_lines: truncated } = excerpt;
  const syntax = useMemo(() => sourceTokens(lines, language), [lines, language]);
  return <>
    <h2>{excerpt.path}</h2>
    {truncated === null && <p className="unknown">Source truncation is unknown.</p>}
    <pre>{lines.map((text, index) => {
      const number = start + index;
      return <div key={number} className={number === line ? "marked" : undefined}>
        {label(number)}
        {truncated?.includes(number) && <span className="unknown">[Line truncated]  </span>}
        {syntax?.[index]?.map((token, i): ReactNode => token.classes
          ? <span key={i} className={token.classes}>{token.text}</span> : token.text) ?? text}
      </div>;
    })}</pre>
    {start > 1 && <button type="button" disabled={busy} onClick={() => onPage(Math.max(1, start - SOURCE_LINES))}>Previous lines</button>}
    {lines.length === SOURCE_LINES && <button type="button" disabled={busy} onClick={() => onPage(start + SOURCE_LINES)}>Next lines</button>}
  </>;
}
