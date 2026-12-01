# AD-2160: A free TypeScript name identifies the global slot

**Status.** Accepted. This applies AD-1920 and AD-1780 to TypeScript global reads.

## Decision

A free identifier names a global slot when lexical scope excludes a local, parameter, module or
import binding. A rule on that written name can fail. The name does not bind the value it reads
or the member it calls.

An ordinary block or object literal can limit runtime resolution. It does not erase the written
name when the lexical frame proves that the name is free.

A candidate writer can replace the value. Report a window at the read when the scan finds that
writer. An unread script leaves the inventory UNKNOWN. A recognized read in a complete scan
with no candidate writer does not open a window. This does not attest to the value in another
environment.

Keep the written name beside a writer-backed window. An outgoing runtime effect cannot erase a
violation that a complete written inventory proves. It still prevents a UML PASS.
Keep a separate dependency on a written script publication when the publication proves one.
An explicit `declare` still supplies its stated premise. An ES import still names its written
target.

When the scan cannot decide lexical scope, keep UNKNOWN. A direct `eval`, `with`, an unread
script, or a competing classic-script declaration can prevent that decision. An outside script
assignment to `globalThis.Math` is a value write. A top-level `const Math` in a classic script
can introduce a different binding, and the scan does not know the script order.

## Evidence

`tests/test_collector_false_pass_ts_implicit_globals.py` checks a forbidden `Math.max` read,
a scanned and an outside writer, a local declaration, `with`, `eval`, an outside declaration,
and an unparsed script. It also checks a written import beside an open global value.

The TypeScript collector reuses its `Builtin` target record for the written name of a known
standard or host slot. The runtime gap is separate. A catalog entry or a contained use alone
cannot establish the runtime binding.
