# AD-1790: Bind Rust binary facts to their Cargo target

**Status.** Accepted.

**Decision.** Bind compiler facts for a binary to the target file that Cargo names. Use that file to
distinguish the binary's compiler definitions from definitions in a library with the same crate name.
Join the binary's module path to the syntax tree of that target. The compiler and the syntax tree
must name the same module body file. The existing reach and selection rules decide the result.

**Reason.** Rustc can give a library and a binary the same crate name. A name-only join then gives
the library facts from the binary and leaves the binary caller without facts (#2133).

**Rejected.** Do not add a `bin_` name rule or guess from `main.rs`. A package can name its binary
and its target file independently. The syntax collector already names each written target.

**Limit.** Test units can add possible reach. They cannot prove a production body or impl pool.
The driver binds the module of an impl even if it inherits all methods. An unbound compiler module
makes the facts incomplete for its possible owners. The check retains pairs with an incomplete
caller or target in any configuration. If the file does not identify a written module, the check
retains the pairs in that binary target. A selected edge still needs an exact join.

**Checked by.** A real same-name library and binary build checks that a compiler-selected method
closes a cycle in the binary. The same scan without the facts stays UNKNOWN.
`type_reach_model_tests.rs` checks a body that is missing in one configuration and an impl with no
binding. A compiled macro adds a body that the syntax scan cannot place. The caller pair stays
UNKNOWN and names the unbound compiler module.
