# AD-2160: A free TypeScript name identifies the global slot

**Status.** Accepted. This applies AD-1920 and AD-1780 to TypeScript global reads.

## Decision

A free identifier names a global slot when lexical scope excludes a local, parameter, module or
import binding. A rule on that written name can fail. The name does not bind the value it reads
or the member it calls. Report that value as a runtime window at the read.

A write to a known global slot can replace its value. Keep the written name and the window.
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
