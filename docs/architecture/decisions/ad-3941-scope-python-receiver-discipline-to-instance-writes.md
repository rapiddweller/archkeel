# AD-3941: Scope Python receiver discipline to instance writes

Status: accepted direction for #2647. This amends AD-2260, rules 6 and 10.

## Decision

Keep the proof in AD-2260. Add one optional contract premise, `python_receiver_discipline`:

> Every call to an instance method defined in the named components supplies an
> instance of its defining class as the receiver. This includes calls through
> aliases, reflection, callbacks and callers outside those components.
> No code adds or replaces an attribute of a scanned class outside its body.

Scope follows the defining class, not the caller. Check visible threats across
all scanned roots. An eligible independent human must approve the premise ID,
text and component set together. A change to any of them invalidates approval.
The contract adds a scoped review to `declarations.premises`. Use the AD-3580
GitHub window review for the digest of the complete entry except `entry_digest`.
Use sorted keys and compact UTF-8 JSON. A role or a digest alone grants nothing.

## Evidence and limits

The Python survey reports the write, class, receiver evidence and threats at
their source sites. Use the existing Python resolver. Keep the original proof
for fresh instances and base classes. Never mark a class bounded by assumption.

Only a direct write through an unchanged instance parameter can qualify.
The premise covers exposure by name, export, import or an indirect call.
It does not prove that the write stores a value on the instance.

- Keep a site for `C.m(x)` and references such as `f(C.m)` when `C` resolves
  to a scanned class. Keep uncertain method bindings. Exclude proven static
  and class methods, instance-bound `super()` and the bound `cls` in its own class method.
  Keep an unbound `super` access, `__func__` and a bound method passed as a value.
- Keep `type(x).m(...)`, `x.__class__.m(...)`, `C.__dict__`, class attribute
  writes and `setattr(C, ...)` at their sites. A visible threat never inherits
  this approval. An explicit foreign receiver remains a violation.
- Keep class decorators, metaclasses and attribute hooks at their definitions.
  Keep the write open for these, unknown bases, class keywords, a matching
  property or possible descriptor, and a subclass with unproved write behavior.
  A subclass instance satisfies the premise but can redirect the write.
- A hidden call such as `alias(Store)` breaches the receiver promise.
  `alias.field = descriptor` breaches the second promise. Keep resolved writes
  at their sites. A type comparison or a type name read is not a call or store.
  Missing coverage remains UNKNOWN.

## Closed grammar for instance stores

The premise supplies receiver identity only. It never extends this grammar.
An unsupported form keeps the window open. The Python survey owns this check.

1. Require complete input. Read all class statements, including nested statements
   and sources outside the roots. Only a uniquely bound top-level class inside
   a root can have bases. An unindexed subclass blocks all candidate stores.
   Outside sources never supply eligible writes. A direct `type` call must
   have exactly one positional argument without unpacking or keywords.
2. Each base must be a plain name. Follow a unique import, including a renamed
   import or re-export, to an indexed class or a supported standard base.
   An unresolved name, assignment alias, qualified or computed base blocks all
   candidates: the missing edge can hide a subclass of any of them.
3. Check all ancestors and descendants. Check both arms of a diamond.
   Stop on cycles and at the depth limit. Without chain analysis, accept
   only a leaf with no base or a supported builtin base.
4. Accept only classes without decorators, type parameters or keywords.
   The body permits `pass`, string literals and ordinary synchronous methods.
   No assignments, slots, properties, decorators or special methods except
   `__init__`. Compare method names with the written name after Python private
   name mangling in each defining class. A collision keeps the window open.
5. Require a positional receiver, no defaults or type parameters, and only
   simple annotations (name, string or `None`). A value is a literal or
   another parameter. Permit `pass`, strings, a return of no value or one
   such value, a direct receiver field store (including an annotated or
   augmented store), and direct receiver method calls with positional values.
   Exclude double-underscore receiver and field spellings. No other receiver
   reads qualify. This excludes passing a receiver or a bound method as a value.

This global hold deliberately trades coverage for a complete subclass inventory.
Do not recover coverage by adding exceptions for individual threats.

`object` supplies the ordinary store. The supported exception classes inherit
it, but `args` is a data descriptor. `ABC` and `Protocol` control class creation
and checks. `Generic` supplies type parameters. `AbstractContextManager`
supplies context operations. None replaces the instance store. Require the
standard binding and exclude special names. A shadowed binding proves nothing.

Not done: special handling of decorators. The CE census has only two writes
blocked solely by a decorator. Frozen and slotted dataclasses also change stores.

## Verdict and undo

Eval alone applies the approval and records the `premise_id` on each dependent
rule. A passing rule reads `CONDITIONAL PASS under assumption <premise_id>`.
Keep the site and premise even when FAIL or UNKNOWN takes precedence.
Absent, stale or unapproved decisions leave the original windows open.
Apply the AD-2665 hold where a rule needs an unapproved declaration.

Revoke the approval and evaluate again to remove all dependent approvals.
Revert the chain proof separately to restore the cross-module base restriction.
