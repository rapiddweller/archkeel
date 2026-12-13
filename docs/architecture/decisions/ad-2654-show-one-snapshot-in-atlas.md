# AD-2654 Show one snapshot in Atlas

Explore needs a repository view of measured imports, module size and located evidence.
Read all three from the same pinned SQLite connection. The Studio client checks the
snapshot ID. One selection and inspector serve all three drawings. Separate queries
can mix snapshots after a rescan.

Import counts and access decisions use different units. Show both. Never derive
one from the other. Keep unmeasured sizes, missing verification, partial scope
and capped evidence visible. A finding without a unique module stays in the totals.
Only Eval decides violations. The 500-line highlight is a display hint.

D3 hierarchy can pack circles, but it does not reserve the label band or place
the isometric districts. D3 chord requires a dense matrix for sparse routes.
Use ordered rings, projected rows and SVG curves. They keep the same module
order across layers without another dependency. Dense views can abbreviate
labels. The inspector keeps the full names.

`tests/test_explorer_atlas.py` checks the SQLite projection and missing data.
`tests/test_studio_atlas_browser.py` checks the controls, selection and shared
request in both themes. It requires Playwright for Python and Chrome.
