# AD-4463 Answer "who calls" from syntax

**Status.** Approved by the owner (architect), December 2026.
The [evidence budget](ad-4454-budget-evidence-collection-by-consumer-and-cost.md) applies.

## Reason

An agent asks "who calls this name?" often. The code index answers with a resolution,
but it must first build a store. The written calls need only a parse of the sources.

## Decision

- The MCP tool `who_calls(name)` reads syntax only. It uses no store, resolver or type checker.
- The consumer is an agent in a live MCP connection. The stage is on request.
  A release core answers in less than 1 s for this repository.
- Every item is a candidate. It is no evidence for a verdict.
  Report, Store, Admission, Model, Eval and the rules do not read it.
- The runner lists the files and asks the collector of each language.
  Python, Rust, TypeScript, JavaScript, Java and Kotlin search, each with the parser of its collector.
  Dart is named as unsupported.
- The suffix file of [AD-738](ad-738-one-data-file-owns-the-source-suffixes-of-both-languages.md)
  selects the collector. It has new rows for Rust, Java and Kotlin.
- The core lists every call, ordered by file and line. The Shell pages them as the other code
  tools do, with `cursor`, `limit` and `next_cursor`. All pages come from one search.
- The line of an item is the line of the called name, also in a chain over several lines.
- The architect approved one export for each collector (`written_callers`) and one export
  of Publish (`who_calls`).
- The architect approved the grants of the runner to the five collectors
  and of Code operations to Publish.

## Limits

- The core reads no contract for this tool. `scan.exclude` and the scan roots do not apply.
  All files that Git tracks or does not ignore are read, tests included.
- A rename is followed only for an import with `as` in the same file (Python, Rust,
  TypeScript, Kotlin).
- Calls through a variable, a callback, a method reference, `getattr` or reflection are not seen.
- The Kotlin parser can read a call with one type argument, such as `name<T>(x)` or
  `name<T> { }`, as a comparison. Such a call is not seen.
- A macro with arguments that are not Rust syntax stays unread. The answer names it.
- A nested repository is named as unread.
- A source file of more than 8 MiB is named as unread. A Python file of more than 2 MB is
  also unread, and a smaller one with many tokens (from about 1 MB) can be.
- A file with a suffix that the suffix file does not list is not searched, for example
  `.vue`, `.svelte`, `.astro`, `.mdx`, `.es6` or `.gradle.kts`. `skipped` counts these files.
- The parse work bound of
  [AD-420](ad-420-bound-parse-work-before-an-in-process-collector-reads-bytes.md) does not apply.
  The Python and Rust parsers refuse deep bracket nesting. The other parsers passed a test with
  200,000 levels. A Rust expression with more than 100,000 operators can stop the process.
  The tool then fails; it gives no partial answer.
  To apply the bound, the runner needs a new grant on the source reader.
- A page holds 80 items, or at most 100 with `limit`, and fits the MCP answer limit.
  `total` counts all items. The other lists are capped: they set `truncated` and keep `total`.
- The connection keeps one paged answer. A new request of another paged code tool ends the
  pages of `who_calls`. The cursor is then refused, and the caller starts again.
- The Kotlin grammar fails on a nested class whose constructor starts on the next line.
  The file is then named in `unread_files`.
- Rust calls inside derive attributes and `macro_rules!` bodies are not found.

### Other limits from the review

These come from code reading. No test in the repository verifies them.

- A linked directory that points outside the root is not read and not named.
  `skipped` counts it as a file of its suffix, or of `(none)`, if it has no known language.
- A sparse checkout can leave out a file whose parent folder exists. The tool drops it silently.
- Collection has no hit bound. The Shell takes at most 16 MiB from the core; a larger answer
  fails.
- The core sends no heartbeat. The silence timeout can stop a large run.
- Long operator chains can be a risk for TypeScript too. A manual run with 200,000 `+`
  operators passed. Python refused the same file and named it as unread.
- False hits: Rust `matches!(e, Wanted(_))` and the content of `quote!` count as calls.
  A Python decorator call is attributed to the decorated function.
- Missed or mislabelled: Java `this(...)`, `super(...)` and enum constant arguments;
  TypeScript `(0, f)()` and `(f as F)()`; a Rust `wanted!()` macro invocation.
  A call in a Kotlin secondary constructor reports `<module>`.

## Alternatives

- Use the code index. It resolves more, but its first answer waits for a scan.
- Use text search. It also matches definitions, strings and comments,
  and it cannot name the calling function.
