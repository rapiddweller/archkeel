# AD-1460: The browser scope of a part is the script closure of its entry page

Status: accepted. Amends AD-540 (the premise guard for globals), AD-788 and the guard of #1546.

## Why

The guard reads each JavaScript, TypeScript and HTML file of the repository outside the scan roots. One write there
that replaces a global withholds the native proof of that global. For the Studio part (`studio/archkeel.toml`, the root
is the repository) this read 184 gaps from files that no browser loads for Studio: three test fixtures and a vendored
grammar (one write with an unreadable name holds every global), `flow.runtime.js` (the report page, 23 gaps) and 14 Node
preloads from a fixture `package.json`. A scope cannot be a hand list: a list drifts from the page, and an exclusion by
folder name can hide a file that ships.

## Decision

1. A TypeScript part states `browser_entry` (an HTML page) and optionally `browser_assets` (folders, default the folder
   of the page). The core derives the browser files: the page, its `<script src>` and modulepreload links, and from each
   loaded script the `import`, `export … from`, `import("…")`, `importScripts("…")`, `new Worker("…")` and
   `serviceWorker.register("…")` and `addModule("…")` with a literal path, transitively. A page names files with
   `<script src>`, `<iframe src>`, `<frame src>`, `<embed src>`, `<object data>` and modulepreload links. Code in a page
   (an inline script, an `on…` attribute, a `javascript:` address) is not read and holds the run. A path that starts with `/` is searched in each assets folder in order; a relative path
   is resolved against the URL of the file that names it. A URL outside the repository is code outside the repository,
   which the premise covers.
2. The guard reads the loaded files outside the scan roots, and nothing else. A loaded file stays in whatever its place.
   Node preloads are not read for such a part: they run in no browser.
3. Nothing narrows silently. A missing entry or assets folder refuses the run. A reference that cannot be followed (a
   path in no folder, a bare name, a path that is no literal, a `<base>` or an import map, an `srcdoc` page, a script element that code
   creates, a `document.write`, code with a syntax error node (the tree can hide a reference), a file that cannot be read or parsed, more than 2,000 files) is the cause of the run: no global has a native proof, and the gap names the file and the reference.
4. A part without `browser_entry` behaves as before.

The collection request carries `resolver.browser` (`entry`, `assets`) only when it is stated, like `bundler`. The frame
schema is regenerated.

## The reader holds what it cannot read exactly (design change after Codex round 3)

Three review rounds found one class: the reader of the page and of the scripts imitated how a browser reads them, and each
difference was a way to load a file that the reader did not see (an inline module import, a quoted `>`, `/boot.JS`,
`type="mod&#117;le"`, one file at two URLs, `./\u0077.js`, `// </script-not>`). A reader that claims to read like a browser
will keep meeting new forms. The rule is now conservative: **a form that the reader does not read exactly holds the run, and
nothing is parsed to guess what it loads.**

1. The reader follows only plain references: `src`, `href` and `data` of the elements listed in the decision, and in a
   loaded script a `import`, `export … from`, `import()`, `importScripts`, `new Worker`, `serviceWorker.register` and
   `addModule` whose path is a string or template literal **without a backslash** (an escape can spell another path).
2. Code in the page is not read. An inline script that runs (its decoded type is JavaScript or a module), an `on…`
   attribute and a `javascript:` address hold the run. A data script (`application/json`, a template) holds nothing.
3. The body of a `<script>` or `<style>` ends at `</name` followed by white space, `/` or `>`, as the HTML tokenizer ends it.
   Nothing in the body is read as a tag.
4. A file has the kind of its loading context, not of its name: a script context reads the file as code whatever its suffix
   says (`/boot.JS`, `/boot.txt`); a page context reads HTML by kind, skips a picture, and holds the run for any other
   document. The character references of an attribute are decoded before it is read (an unknown named reference holds
   the run). A visit is keyed by file, URL and kind, so one file served at two URLs is read at both.

Studio loses nothing: `explorer.html` has script tags only. A page that needs inline code states its scripts as files.
Not covered, as a documented limit: a JSON or CSS module that a bundler loads is read as a script and holds the run when it
does not parse.

## The class hold: a loaded script that can load or write markup holds the run

A loaded script can load a file that no entry names without any reference the reader can follow: it creates an `iframe`,
`script`, `frame`, `object` or `embed`, or it writes markup (`innerHTML`, `outerHTML`, `srcdoc`, `insertAdjacentHTML`,
`document.write`, `document.writeln`). The reader never follows these; **it holds the run**, and so does a `createElement`
whose tag it cannot read (a variable): that tag can be any of them. A plausible page does not need this in a loaded
script, and Studio does not: its three helpers (`element`, `svgElement`, and the former `svgStoryNode`) are closed
factories with one literal `createElement` call per tag, typed by a union, so a new tag is a compile error until it is
added (`studio/src/studio-dom.ts`).

## The URL-bearing sinks hold too (round 7)

The same reason covers every way that a loaded script can name a URL: it writes the member `src`, `srcdoc`, `data`, `href`,
`action`, `formAction`, `codebase`, `innerHTML` or `outerHTML` on any receiver (also `+=`, a literal subscript, any letter
case); it writes `location` or a member of it, or calls `location.assign`, `location.replace`, `window.open` or `open`; or
it calls `setAttribute` or `setAttributeNS` with one of these names or a name that is no literal. The reader never follows
these; it holds the run. A read of the member holds nothing. The reader does not model scope: a project function named `open`
reads as `window.open`, so Studio renamed its function to `openItem`, and `svgElement` sets its 28 attributes from a closed
table of literal `setAttribute` calls (`studio/src/studio-dom.ts`).

Open question, tracked in a P2 issue: this is a list of loader sinks, and the list can only grow. The lasting form is an
allow-list of the members that a loaded script may write.

## The entry and the encoding (round 9)

The reader assumes that the entry is served at `/`. That holds only when the entry sits at the top of an assets folder, so an
entry in a subfolder of every assets folder holds the run (it does not derive the served URL). A page that starts with a BOM
other than UTF-8, or has a NUL byte, holds the run: the reader reads UTF-8 only. Studio is unchanged (`explorer.html` is at the
top of `src/archkeel/cli/assets`).

## How a loader reads a path (round 11, from the verification run)

A name such as `a.js` is not one thing. The reader gives each loader the form that a browser gives it:

- **URL** (`src`, `href`, `data`, `importScripts`, `new URL(path, import.meta.url)`): `a.js` is a URL relative to the
  file that holds it, with or without `./`.
- **Document** (`new Worker`, `SharedWorker`, `serviceWorker.register`, `addModule`): `w.js` is relative to the URL of the
  document that runs the script (the page that loads it; the entry is at the top of its assets folder, so for the entry
  it is `/`). `<base>` still holds the run.
- **Module specifier** (`import`, `export … from`, `import()`): a bare name is a package name that an import map would map,
  and the reader does not read import maps, so it holds. `./a.js` and `/a.js` are followed.

A script that a `Worker`, `SharedWorker` or `serviceWorker.register` runs is its own document: its own URL is the base of its
paths (a worker's `new Worker('./child.js')` is next to the worker, not next to the page).

A visit is keyed by file, URL, kind and document URL, because the same script run in two documents reads a Worker path
differently.

## Rejected

- A key that lists the files of the page: a second source of truth for what the page loads.
- Skipping `fixtures/` by name: it hides a file that ships and decides by a string.
- Reading `<script src>` against the folder of the page only: the Studio server serves one URL space from two folders.

## Counter-examples (`native/typescript/src/browser_entry_tests.rs`, `native/collect/src/config_tests.rs`)

- A file that the entry loads and that writes `window.open` still holds `open`. A file that no entry loads and that writes
  `window.close` does not hold `close`; without an entry both hold (the control).
- `./deep.js` is relative to the URL of the file that names it, not to the page.
- `import("/a" + x)`, a path in no folder, `import "lodash"` and a worker path that is no literal each hold every global.
- `document.createElement("script")`, `document.write` and a service worker path that is no literal hold every global
  (a loaded file can load any file by them); a literal service worker path is followed; `createElement("div")` is no script.
- A `<base>` element, an import map and an `srcdoc` page hold every global. `<iframe src>`, `<frame>`, `<embed>`, `<object data>`
  and an `addModule` path are followed.
- Code in the page holds the run and is never parsed: an inline script (module or classic, also with a spelled type), an
  `onclick` attribute, a `javascript:` address (also `jav&#x09;ascript:`), `// </script-not>` in a script. A data script
  (`application/json`, also `appl&#105;cation/json`) holds nothing.
- Quoted `>` in an attribute (`<script data-note=">" src=/w.js>`), `x < y <script …>`, a comment and a `<style>` before the
  script do not hide it.
- A backslash in a path literal (`import('./\\u0077.js')`, a template, a worker, `importScripts`) holds every global.
- Code of a loaded script that does not parse in full holds every global.
- A missing entry refuses; assets without an entry, a path with `..` and a non-TypeScript part are invalid.

## Not done

A file that a loaded script fetches and runs through `eval` or `Function` is not followed. The guard already holds every
global for a loaded file outside the scan roots that runs code (`eval`, `Function`); a scanned file keeps the rule of the
scan. A server that adds scripts the page does not name is outside the repository.

The loaded ELK bundle (`elkjs-0.12.0.bundled.js`) stays unproven: it spawns a worker with a path that is no literal
and the guard cannot bound its writes (see the owner note on ELK). The two layout scripts that Studio now scans bring
their own gaps of the form "namespace effects are not statically bounded" (the IIFE `(function (global) {…})(window)`
form); the same form holds the browser part.
