# AD-1660: A confirmed method call is a named use of the type of the member

Status: accepted. Amends AD-1185 (item 4: "the named use of M still needs its publication route") and AD-1550.
Cut 2 of the native-zero design (`designs/NATIVE-ZERO-DESIGN.md`). This change can turn a held pair into PASS, and it
exposes violations that a named hold masked.

## Why

AD-1185 settles a receiver candidate `(C, M)` when the compiler resolved the call to a function in another file.
When the compiler confirms the candidate (the callee is the member `m` of the type of `M` in the file of `M`), the
candidate stayed a named hold: no rule judged the use of the type. On `9d9c435fb`, 714 interface pairs and
7,814 requires pairs were held.

## Decision

1. **Driver.** A `call` record has `callee_ty`: the ADT of an inherent callee (`impl S { fn m }` gives `S`). A trait
   method, a function or a foreign callee give `null`.
2. **Confirmed.** A named candidate `(C, M)` of an inherent block whose type the scan knows is confirmed when every
   configuration holds the place in a library unit with the same one callee, the callee is in the file of `M`, and
   the type of the callee is the type of the block. Nothing else is confirmed. A second type with the same method
   name in the same file keeps its candidate.
3. **Named use.** A confirmed candidate leaves the pool and becomes the import that `member_edge` writes for a proven
   call: it names the type of the member (AD-604 item 1), with the publication route of the type. The call is the
   evidence. The interface rule judges it against the `public` list of the target component. What an argument can
   run is the doubt of another pair, so it is not read here.
4. **Requires.** An import of a member use is judged through its type. A hop of the publication route of the type
   that lies in another component, and that a `through` port of the source covers, permits the use (as the written
   name would). Without such a hop the use is judged by the module of the member, as any import.
5. **Physical edge.** The `selected_impl` edge of AD-1185 stays for the cycle rule. This cut closes no cycle.

## Is a method covered by the port of its type?

An inherent member: yes, because AD-604 item 1 says the symbol of a member import is the type of its block, and the
interface rule judges that symbol. A trait method or a trait impl: no AD says so, so a published type does not cover
them. This cut never confirms a trait method (`callee_ty` is `null`). The `selected_impl` rule of AD-1136 is unchanged.
A confirmed trait-method use without a port stays a FAIL. The fix is a real port with a reason, never a wider rule.

## Effect on the self-check (local run, `ARCHKEEL_ALLOW_BUILD=1`, base `9d9c435fb`)

| Rule | Base | This change |
|---|---:|---:|
| `NATIVE-INTERFACE-BOUNDARY` held pairs | 714 | 26 |
| `NATIVE-REQUIRES-COMPLETE` held pairs | 7,814 | 7,753 |
| `NATIVE-NO-MODULE-CYCLES` held pairs | 29 | 29 |
| violations | 0 | 0 |

The first run of the cut gave 85 violations (10 interface, 75 requires). Each is a use of a type that no port
promised. The contract now states them: 6 `public` entries and 37 `through` ports in 31 `requires` entries (9 new
entries), each naming a type (`module:Type`), never a whole module.

## Counter-examples that were tried

`tests/test_cli_native_rust_confirmed_use.py` (real driver, `cargo run` counter): a published type passes; a type
without a `public` entry fails; a type without a port in the `requires` entry fails; a second type with the same
method name keeps the hold. `type_reach_filter_tests.rs` pins the type match, another type, another module, another
callee file and a trait method.

## Not done yet

- A trait method has no port promise; its confirmed call stays held.
- The `impl` keyword of the block is the evidence of an execution hold (AD-1550), not the member.
- A call that a macro body writes has no place and stays held.
