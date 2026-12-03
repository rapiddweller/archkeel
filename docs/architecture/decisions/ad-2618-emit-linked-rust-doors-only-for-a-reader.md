# AD-2618: Emit linked Rust doors only for a reader

The Rust reader can add release door rows after it verifies the check
inventory and the corresponding linked receipts. The indirect-call
reader uses the linked window rows and skips the door rows.

Keep release door rows when the producer has check runs to announce.
Omit them on windows-only paths. The driver still measures handovers
before the MIR walk on both paths. Keeping the door rows unconditionally
adds records that the windows-only reader never reads.

The observable control reads the raw linked receipts for both paths.
Both prove the function-pointer window. The configured scan also
proves a forbidden door that exists only in the release build.

| Record | Check | Release with a written reader | Release for windows only | Reader |
|---|---|---|---|---|
| `build`, `str`, `end` | Yes | Yes | Yes | The written and indirect readers verify the binding and framing. Each reads its names from `str`. |
| `indirect_inventory`, `indirect_call` | No | Yes | Yes | The indirect reader checks inventory coverage and reads call sites. The written reader skips these rows. |
| `door_bindings`, `door_site`, `door_unlocated` | Yes | Yes | No | The written reader reads bindings, sites and unlocated evidence. The indirect reader skips these rows. |
| `cfg_gate` | Non-test units | No | No | The written reader uses these rows to find gates that no configuration built. |
| `test_registration` | Only in test units with a bound registration and test sources excluded | No | No | The registration fixture checks each written test and wrapper. The production written reader skips test units. |

The CLI checks every kind that its two release paths emit. The
unlocated-row test in `native/rust/src/type_reach_written_tests.rs`
and the registration fixture cover the optional records. No reader
used `test_registry`, so the driver no longer emits it. The fixture
checks its absence in a standard harness and tests that a reexported
harness gives no registration.
