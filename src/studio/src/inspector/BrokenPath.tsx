import { Fragment } from "react";

// A path breaks only after a dot or a slash, so a long name wraps without a gap in the middle of a word.
export function BrokenPath({ text }: { text: string }) {
  return <>{text.split(/(?<=[./])/).map((part, index) => <Fragment key={index}>{part}<wbr /></Fragment>)}</>;
}
