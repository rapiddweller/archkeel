# AD-3203: Hold unmeasured Rust re-export routes

Status: accepted.

The compiler records a written binding, its definition, and the bindings of each
compiled module. It does not record every intermediate re-export on a use site.
The same compiler identity on another binding does not prove that the route used it.

The hold reads the site's compiler identity and origin, and the binding's name,
identity, visibility, and module. When a visible binding in the target has the same
identity and the target symbol, the rule is UNKNOWN unless a written name or the
definition already proves a violation. This keeps AD-2260 rules 5 and 12: the
compiler is the resolver and an unmeasured route cannot give PASS. Different compiler
identities do not identify the same item.

The Rust target-symbol probes cover private and public facades, three hops, a glob,
and a rename. They also check missing compiler facts and unmeasured macro expansion.
