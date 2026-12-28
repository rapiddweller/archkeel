# AD-3990 Python trust model

**Status.** Accepted by owner decision. Follow-up to #2724 and #2725.

**Reason.** A written type tells ArchKeel which declaration to inspect.
It cannot establish which objects a caller supplies or how Python changes
them at runtime. A verdict must state the assumptions behind that evidence.

**Decision.** Treat written annotations as type contracts. A call
through an annotated parameter reaches the declared type, and no check reads
every caller. ArchKeel
does not verify the flow of values into annotated names or containers.
The collector still needs evidence for the annotation's meaning.

The Python profile assumes that scanned code does not modify standard
library or third-party library objects at runtime. This includes classes,
metaclasses, functions and code objects. State this assumption in the
existing scope premise on every Python verdict (AD-540).

Direct evidence takes priority. `ClassWrites::mutates` checks for visible
attribute assignments, `del`, `setattr` and `delattr` through tracked
names and aliases across the scan. A write such as `Mapping.get = other`
withholds the dependent proof. Passing a dependency to an unbounded
call can also withhold the proof. The report shows the resulting hold.
A possible alias can invalidate evidence but cannot prove identity.

**Limits.** The collector does not guarantee detection through containers,
`__class__` chains, `__code__` replacement, `globals()`, reflection, call
results or implicit operator dispatch. Some checks catch specific forms.
An undetected modification can invalidate a verdict. Do not infer runtime
integrity from the absence of a hold.

**Amendment, December 2026 (AD-4112).** The member check of `complete_requires` does not use this
withholding. The type checker names the class of the value, and the grant decides. A write such as
`Mapping.get = other` therefore does not change the result of a member read. The other checks
withhold the proof as before.

For project objects, apply the integrity assumption only within the scope
of an approved group or premise (#2718). Otherwise, the project rules
still require their usual evidence. The profile grants no project approval.

**Amendment, December 2026 (P4 Part A, owner decision).** The collector does not check the
runtime integrity of classes or libraries. It keeps the written declarations and root shadow
evidence. When a written reference with `Use::Write` targets a method, the collector records
that the method binding can change. Eval uses this evidence to withhold signature conformity.
`exec`, runtime aliases and computed writes do not establish this evidence.
