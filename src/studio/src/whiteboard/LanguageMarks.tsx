import type { StudioItem } from "../model/studio-model.js";

import { languages } from "./card-details.js";

export function publishedLanguages(item: StudioItem) {
  return [...(item.languages ?? []), ...(item.language ? [item.language] : [])];
}

export function LanguageMarks({ item }: { item: StudioItem }) {
  const values = new Set(publishedLanguages(item));
  return <span className="ak-language-marks" aria-label="Published languages">
    {Array.from(values, lang => {
      const known = languages.get(lang.toLowerCase());
      return <span key={lang} data-language={lang.toLowerCase()} aria-label={known?.[1] ?? lang}
        title={known?.[1] ?? lang}>{known?.[0] ?? lang}</span>;
    })}
    {item.language_unknown && <span title="Additional language unknown" aria-label="Additional language unknown">Unknown</span>}
  </span>;
}
