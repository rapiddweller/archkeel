# AD-2532: Python own-state evidence distinguishes local classes

**Status.** Proposed.

A bare name in another module does not expose a class if existing binder facts
prove that the name binds to a distinct, plain top-level class. A qualified or
imported occurrence still holds the own-state decision. An ambiguous binder,
class decorator, base, or namespace access cannot establish this distinction.

The collector keeps its existing conservative model for actual imports and
does not follow instances or values. The writer test covers independent local
names, direct and qualified foreign member calls, and a replaced binding.
