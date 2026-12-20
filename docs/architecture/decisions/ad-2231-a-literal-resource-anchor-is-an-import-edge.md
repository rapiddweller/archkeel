# AD-2231: A literal resource anchor is an import edge, and a literal availability probe is no site

**Status.** Owner decision. The architect accepted it in the review of #2828, 17 December 2026.
It extends [AD-472](ad-472-a-direct-literal-import-call-is-a-python-import-edge.md) and
[AD-3612](ad-3612-observe-python-resource-lookups-at-use.md). It answers item 3 of
[AD-3924](ad-3924-an-import-table-read-is-an-exact-site-until-its-receiver-is-proved.md) for two
literal forms only.

## Decision

1. `files("a.b")` is a static import edge to `a.b` and no gap. The call has one positional argument
   and no keyword. The argument is a text written in the source with an absolute dotted name.
   The edge is no fixed runtime load: the closed loader set of AD-1770 does not change.
2. `find_spec("a") is None` and `find_spec("a") is not None` are no site. The argument is a text
   with a top-level name, and the compare has one operator. `None` can be on either side.
3. The callee is a name that only an import of `importlib.resources.files` or of
   `importlib.util.find_spec` binds in its owning scope, with no star import. This is the binding
   proof of the literal loaders of AD-472 (`module_scopes::imports`). No scanned root shadows
   `importlib`.
4. The written import of `find_spec` joins the bindings of AD-3612. Its site goes when the binding
   is sole and no other module can take it.
5. An anchor that is a hazard name keeps the site of a written import of that name:
   `files("site")` stays an import-system site.
6. A resource anchor returns a reader, not the module. An outside script that calls it withholds
   no symbol records. A literal import call of AD-1049 still does, because it returns the module.

## Reason

CPython resolves a text anchor with `importlib.import_module` (`importlib.resources._common`). The
call imports what `import a.b` imports, and the scope premise of AD-472 covers both in the same way.
The reader that it returns reads files. It imports no module by a name given at run time.

`find_spec` of a top-level name asks the finders of `sys.meta_path` and imports nothing. A dotted
name imports its parent package. The identity test with `None` keeps the spec inside the
expression, so no use of its loader can follow.

A custom finder or loader changes both results. It needs a write of `sys.meta_path`,
`sys.path_hooks` or `sys.path_importer_cache`, and that write is its own import-system site. Code
outside the repository is the stated premise, as for every written import.

## Not done

- `import importlib.util` with `importlib.util.find_spec(...)`, and a name from a loop over a
  module tuple, stay sites. The module binding of `importlib` reaches `import_module`. A finite
  table of names needs its own proof (AD-3924 item 3).
- `import importlib.metadata` with `version(...)` keeps its import gap (AD-716).
- A key read of `sys.modules` or `sys.path` stays an import-system site (AD-3924, AD-2426),
  except the membership-test and iteration forms that AD-2087 exempts.
- `import a.b as m` with `files(m)` stays a site. Owner decision, 20 December 2026 (#2231): no
  binding proof for one more written form. The contract covers the case with an approved window
  ([AD-4454](ad-4454-budget-evidence-collection-by-consumer-and-cost.md); Hydra stop rule). This
  and the three limits above are the known limits of #2231; AD-716 stays unchanged.

## Counter-examples

`hazards_anchor_tests.rs` keeps each of these open: a dotted probe, a spec that leaves the call,
`==`, a chained compare, a second argument, a computed or relative or keyword anchor, an f-string
with a field, a rebound or parameter or star-shadowed or handed-out callable, a re-exported `files`,
the attribute form, `files("site")`, a scanned `importlib` package, and a scanned custom finder.
Three mutations fail the tests: no binding proof, a dotted or `==` probe, and no outside filter.

## Rejected

- Remove the site and keep no edge. A rule that forbids the edge to `a.b` would then pass.
- Treat the anchor as an import call of AD-1049. It would withhold the symbols of the package for
  an outside script, but the call hands out no module.
