# AD-2560: Read Rust callback doors at the naming site

The written path or closure body supplies the dependency on a callback target.
Keep its source and target in the written inventory, as required by
[AD-2260](ad-2260-doors-and-windows-the-one-model.md).

Use the linked instances to check coverage of a generic invocation. If the build
provides no instance, or any instance lacks a bound target, keep the gap at the
invocation. A bound instance does not add a dependency from the generic function.

The generic function calls its parameter. It does not name the target. An edge
from the generic function can reverse the written dependency and create a false cycle.

The compiled regression passes a closure and a named function from `b` to
`a::apply`. Both cases retain `b → a` and `b → c`. Neither adds an edge from `a`.
The open control keeps UNKNOWN. A separate control retains a cycle when one
build contains both written edges.
