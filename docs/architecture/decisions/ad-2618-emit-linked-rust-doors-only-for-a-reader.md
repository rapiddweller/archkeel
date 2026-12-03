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
