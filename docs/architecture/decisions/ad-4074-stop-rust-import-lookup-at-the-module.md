# AD-4074 Stop Rust import lookup at the module

The route lookup crossed into a parent module. A child used a glob
import. An unrelated parent import with the same name and compiler
identity supplied the route. This gave PASS without a proven route.

Stop after checking the enclosing module. Keep the existing resolver.
The compiler identity alone does not identify a re-export (AD-3026).
The child glob stays unproven. An explicit import in the child works.

`test_cli_native_rust_facade_grants.py` checks both forms and the call
site. It also checks a separate inherent implementation. AD-2403 keeps
the implementation as the physical owner. A written facade that binds
the owner still decides permission alone.
