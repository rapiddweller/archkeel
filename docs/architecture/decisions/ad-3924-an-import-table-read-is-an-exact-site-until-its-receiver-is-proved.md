# AD-3924: An import-table read is an exact site until its receiver is proved

Status: accepted. Extends [AD-1820](ad-1820-a-window-pattern-accepts-a-finite-set-of-sites.md)
and [AD-2451](ad-2451-approve-exact-outside-expressions.md).
It answers ArchKeel #2346 and #2345 (DATAMIMIC CE #834) in part.
Amended by [AD-2087](ad-2087-a-key-read-of-the-import-tables-is-no-import-system-site.md): a
single membership test and a loop over `sys.modules` or `sys.path` through the sole `import sys`
are no import-system site.

## Decision

Do not add a class pattern for `sys.modules` lookups. A `window_patterns` entry of kind
`python_import_system` already approves one exact site. Its witness binds the item, the
token-normalized statement and the observed effect.

This gives the behaviour that #2346 asks for, with one exception:

- A changed literal changes the digest. The entry is stale and the window is open.
- A computed key, a write, `del`, `setdefault`, `pop`, iteration and an alias of `modules` are
  other statements. They do not share the witness of the approved read.
- A mutator chained on the read (`.__dict__.update(...)`) adds a second site beside the read. The
  read keeps its witness. The mutator site has its own witness, and it stays open.
- A loader chained on the read (`.__loader__.exec_module(...)`) is reported as one loader site.
  The survey emits no separate import-table site, so the read's entry cannot apply to it.
- An equal second site in one item shares the anchor. It is ambiguous and open.
- A comment or a blank line keeps the witness.

`hazards_import_read_tests.rs` pins each of these.

## Not done yet

1. A rebound `sys` keeps the witness. `sys = other` above the read does not change the item name
   or the statement text, so the entry still applies. The counter-example "a rebound `sys` or
   `modules` name must stay open" does not hold for an exact entry. Close it by adding the proof
   that the receiver has one binder (`Binders::count`) to the operation of the witness. Do it for
   a receiver that is not unique only, so that no existing digest changes.
2. The entry does not state "read only". The reviewer reads the statement. A typed witness for a
   read-only lookup changes the facts wire. A published schema never changes, so it needs a new
   protocol version.
3. #2345 needs its own slice. `find_spec` and `importlib.resources.files` are exact
   `python_runtime` sites today. A no-load proof needs a closed module-level tuple of names, a
   literal anchor that names the containing package, and a premise that a rule can read, for
   example `installed_product_frame`. Contract text that no rule reads is not enough.

Until slice 1 lands, a reviewer must not approve a `sys.modules` read in a module that rebinds
`sys`.
