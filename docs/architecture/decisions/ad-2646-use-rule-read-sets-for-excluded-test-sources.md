# AD-2646: Use rule read sets for excluded test sources

Implicit test exclusion leaves the run scope open. A rule has a narrower
read set: the module facts that can change its result. The model tests each
excluded module against the existing read set. Eval holds a rule only when
that test finds a match. A violation with sufficient evidence still gives
FAIL.

The linked Python and TypeScript collectors attach the module identity that
they assign to the excluded path. The model does not infer a module from the
path. A file without an identity can affect any source scope that the rule
reads. The frame still reports the excluded paths.

Holding all source rules hid valid decisions outside the excluded scope.
Using the observed module inventory to filter the names would discard the
missing modules. For an inside contract, the model uses the mount's package
and exact module declarations when checking an excluded module.

The Explorer fixture checks a store isolation rule outside an excluded model
test. It also checks UNKNOWN for a rule that reads the omitted source and
FAIL when a scanned file breaks that rule. The model test removes the module
identity and confirms that the exclusion then holds the isolation rule.
