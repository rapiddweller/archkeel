# AD-4460: A page element that loads another document holds the page

**Status.** Owner decision, 20 December 2026, for the release blocker #2264. Amends
[AD-2460](ad-2460-typescript-page-load-boundary.md).

## Reason

AD-2460 bounds the outside scripts of a scanned page by its written loads. The collector read only
`<script>` elements as loads. A page with `<embed src="../outside.html">` or `<frame src=…>` gave
PASS, but Chromium runs the scripts of that document, and `parent.Math = …` changes the page.
An unknown element, `<portal>`, `<fencedframe>`, and a link or form with a named `target`
(the new document keeps `opener`) also gave PASS.

## Decision

The TypeScript collector checks each start tag of a scanned page with one allow-list. The source is
the WHATWG HTML Living Standard: the element index, the obsolete `frame` and `frameset`, the valid
navigable target names and the link types. The table is in
`src/engine/collection/collectors/typescript/src/page_documents.rs`.

A start tag can load another document that reaches the page when:

1. It is `iframe`, `frame`, `embed` or `object` (a child navigable), with or without a URL.
2. It is `a`, `area` or `form` with a `target` other than empty, `_self`, `_parent` or `_top`.
   `_blank` holds only with `rel=opener`, because `_blank` implies `noopener`.
3. It is `button` or `input` with a `formtarget` other than empty, `_self`, `_parent` or `_top`.
4. It is `link` with a `rel` token outside the link types that only fetch (`stylesheet`, `icon`,
   `preload`, `modulepreload`, `prefetch` and others). `import` and `prerender` hold.
5. It has an `is` attribute (a customized built-in element).
6. Its name is not in the index (a custom element, `portal`, `fencedframe`, an unknown or a newer
   element) and it has an attribute other than a plain global attribute (`id`, `class`, `style`,
   `title`, `aria-*` and others). A `data-*` attribute holds too.

Each such tag is a page load with the unresolved cause "the HTML page loads another document that
can reach its scripts". It uses the existing `PageLoadTarget::Unresolved`, so the window inventory
is UNKNOWN. No interface changes. A navigation of the page itself (a plain link, a form without a
target, `meta http-equiv=refresh`) replaces the page realm, so it does not hold. An image, media,
a stylesheet and a fragment link load no document that runs scripts.

## Rejected

- A list of dangerous tags or sinks. Each review round found one more form (#2264).
- Following the nested document as a page load. It can turn some UNKNOWN results into PASS or
  FAIL, but it is not needed to stop the false PASS.
- Replacing the hand-written tokenizer with html5ever now (AD-3245). It can replace the
  tokenizer but not the decision table, and it adds a dependency inside a release-blocker fix.

## Limits

- Page code that creates an element at run time is not covered. The inline script
  `document.body.insertAdjacentHTML('beforeend', '<frame src="../outside.html">')` still gives
  PASS. This is a known limit under the claim in
  [AD-4107](ad-4107-govern-structural-boundaries.md#amendment-what-a-pass-states).
- An embedded document inside the scan roots holds the page even when that document is harmless.
- An element that the standard adds later is held when it carries a URL-capable attribute.

## Tests

- `tests/unit/page_documents_tests.rs` of the TypeScript collector.
- `tests/test_collector_false_pass_ts_embedded_documents.py`.
