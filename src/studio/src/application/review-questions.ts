import type { ReviewQuestion } from "../api/studio-api.js";
import type { VerificationRule } from "../model/verification-model.js";

export function reviewSelection(reviewQuestions: ReviewQuestion[], principle: string, search: string, view: string) {
  const keyword = search.toLowerCase().trim();
  return reviewQuestions.filter(q => (!view || q.view === view)
    && (!principle || q.principles.some(p => p === principle))
    && [q.id, q.title, q.ask, q.view, ...q.principles].some(value => value.toLowerCase().includes(keyword)));
}

export function relatedRules(question: ReviewQuestion, rows: readonly VerificationRule[]) {
  return rows.filter(rule => question.kinds?.includes(rule.kind));
}
