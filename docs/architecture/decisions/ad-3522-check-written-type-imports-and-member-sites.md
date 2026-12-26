# AD-3522: Check written type imports and member sites

**Status.** Superseded for receivers and member sites. The collector no longer resolves members itself. [AD-4522](ad-4522-hold-python-module-dependencies-for-open-call-names.md) replaces both with Pyrefly targets.

**Cause.** The grant check discarded guarded names even when the collector proved their written binding.
The member check treated construction results and inheritance as additional member accesses.
A parameter could keep its original type after a new assignment.
A qualified class missing from a local module could incorrectly become an external target.

**Decision.** Eval uses the same name evidence for the grant and its access record.
A guarded import can use its proved written binding when the route is complete
or the type guard alone withheld the re-export route (AD-504).
This proves no runtime origin. A missing imported name withholds the facade hop even without an explicit export list.

The Python collector resolves qualified local annotations through the existing class and import indexes.
It discards a parameter annotation as receiver evidence when the function rebinds the name.
Eval checks calls and references for member grants. It keeps type relationships in the model.
A decided local call with no graph target is outside this check.
Unresolved calls, unresolved references and partial targets keep distinct reasons and their original evidence.

**Limits.** A reassignment anywhere in the function can hold an earlier access.
No name match alone establishes a provider. Unknown receivers retain their holds.
A blanket grant for type-only imports could hide a forbidden dependency.
A second type resolver would duplicate the producer's authority.

**Tests.** The Python routes tests check a missing alias source.
The native Python import CLI tests check direct and facade grants, a forbidden sibling,
a missing name, a replaced receiver, a qualified annotation and an independent module violation.
The shop and review tests check the remaining holds.

A plain module alias can hide a missing target or a cycle behind a facade.
Check all module-level alias links for this uncertainty. Publish hops only for re-exports.
The guarded import controls in `test_cli_native_python_reexport.py` cover both failures and a valid chain.

A possible write to a local module invalidates the receiver evidence from its imports.
Use the survey's existing set of escaped modules for both direct and module-qualified bindings.
The set covers the whole module. A write to another name can thus hold a receiver.
Tests compare direct assignment and `setattr` with an unchanged facade for both spellings.

Module statements and function bodies use the same member resolver. A module is the source
of a module-level access. It has no function definition ID. Keep bound but unresolved
receivers open, including uses before assignment and after replacement. This inventory does
not cover arbitrary expressions or unknown names without a module binding.
The tests in declared_tests.rs and scan_method_tests.rs check both collection and enforcement.

## Receiver identity before builtin spelling

A sole import can bind a class to a builtin name. Resolve that binding before checking
builtin visibility. An alias record on a facade describes the public name. Follow its
proved import to the defining class for member access. Keep the written import as a
separate obligation. Never authorize a member from the spelling of a builtin.

Read the original annotation expression once for each indexed return or field. Use the
same resolver for parameters and local annotations. An annotation on a variadic parameter
describes its elements. It gives no receiver type for the tuple or mapping itself.
A quoted type has no proven binding here. A local assignment can hide a module name.
This is evidence about declarations. Runtime changes to mutable values remain outside
the type proof. The re-export CLI tests check the allowed member, its forbidden sibling,
shadowing, quoted types and variadic parameters.

## Local instances and changed receivers

For an untyped local variable, accept a sole construction of a plain class in the same
module only if the class has no base, decorator or special method. Use the existing
class write inventory to exclude changed allocation, class identity and methods.
A computed write through an object namespace can change any method.
Keep even unrelated local constructions open when this write is present.
An imported constructor does not supply this proof.

Limit the proof to a two-statement function. Assign the result of a no-argument
construction and return a direct method call without arguments on that receiver.
An argument could expose the class before the next invocation.
A method can expose its class through its receiver on a previous call. Accept
only methods with a literal return, a bare return, a string literal or a pass statement.
The lookup must precede any other operation on the receiver. A closure or a prior
method could pass it to unknown code. The class write inventory must see just one read of the class name.
Include defaults, decorators and nested bodies. A second read, an attribute with
the same spelling or a named import can veto the proof even in an unrelated module.
A namespace lookup can expose a class without spelling its name. Withhold this
proof on indirect reads, including read-only mappings and aliases of globals.
Only the resolved local binding can establish identity. The decorator control places
the decorator on a separate definition. AD-518 excludes the body of a function
that a decorator can replace from this declaration index. The test makes no claim
about coverage inside such a function.

Record attribute writes and deletes in the body that already collects reads. A changed
member, a changed class or an alias that can write the receiver can invalidate the target.
Keep the access site undecided. A separate proven violation still takes precedence.
This is a body-wide test. It can hold a read before a later write. It does not follow
arbitrary value flow, containers or effects in called functions.

The Orders matrix compares M-local-member with M-replaced-member. Both activate a type
grant. Check REQUIRES-COMPLETE separately from the hygiene holds. The write of
M-replaced-member is on a fresh local instance, so it is own state and opens no window
(AD-3647). Only REQUIRES-COMPLETE stays UNKNOWN.
