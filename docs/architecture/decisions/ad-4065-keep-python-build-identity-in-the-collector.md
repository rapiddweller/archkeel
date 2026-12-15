# AD-4065 Keep Python build identity in the collector

The owner approved these interface corrections. Both callers passed the
collector's own build identity back to it. The contract called that value text.
Keep `BUILD` private. Both reply paths use it directly. The subprocess and
Collect no longer select the version or code digest.

Declare the navigation manifest as optional text and its error as the existing
FACTS `CollectorFailure`. Project refusals and invalid evidence remain distinct.
The contract grants no new member access.

Declare the two positions of `Map` and `Result` separately. A tuple in one
position changes the arity. As for `Optional` and `List`, the logical type
is `DeclaredType`. Eval still cannot compare the Rust `Box` wrapper.
`TreeError.Source` carries `SourceProblem` and a list of paths, not text
and paths in a single tuple.

Check Python navigation, compressed replies and the contract tree. Compare
S8 differences and missing evidence separately in the self-check.
