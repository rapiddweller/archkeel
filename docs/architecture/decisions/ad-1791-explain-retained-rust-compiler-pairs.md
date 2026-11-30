# AD-1791: Explain retained Rust compiler pairs

**Status.** Accepted.

**Decision.** Keep the first verified compiler configuration that prevents exclusion of a Rust
dispatch pair. Include its cause and the available caller and impl sites in the frame and its
explain payload. Preserve the gap reason, identity and effect.
For a runtime window (AD-1800), the explanation carries the evidence on the linked gap.

**Reason.** The filter already knows why a configuration keeps a pair. A Boolean result discards
evidence that tells the reader which file or configuration to check first.

**Rejected.** Do not run a second reach check for the report. Do not read a display string to
recover the compiler result.

**Limit.** The explain payload keeps its existing sample limit. The frame carries the full
collector evidence. The private worker transfer preserves it without changing the published
facts schema. A file without a line identifies a module. A syntax candidate can supply a site
when the compiler gives no impl witness. A named-site hold that bypasses the filter has no
compiler result.

**Checked by.** The compiled binary macro probe checks the cause, configuration and sites in both
outputs. The self scan compares the verdict and hold count of each rule.
