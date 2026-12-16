# AD-4056 Scope Discovery views before counting

**Reason.** Discovery showed test paths again outside Atlas. A contract-free
snapshot also had no matrix, even when it contained local imports.

**Decision.** Workspace owns the Show tests switch and restores it with the
visit. Studio starts with test paths hidden. MCP retains the full scope unless
the caller requests the same filter. Explorer applies the shared path rules
before it counts rows. Temporary SQLite views limit a single read connection.
Map cursors and aggregate links retain their scope. No snapshot data changes.

The matrix uses the same observed groups and import records as Currents.
It links the consumer and provider to their measured modules. A group does
not imply ownership. For contract components, keep access evidence even
when no import count exists. Do not invent a zero count.
Keep the end of long provider paths visible. The selected cell retains
its full path label when the user moves to the module pair selector.

Report owns premise identity and rule reach. The contract view shows both
the reporting rule and the rules that use a window. An external review
digest identifies the premise. Only a unique recorded definition can supply
its component. Missing evidence does not establish independence.

**Limits.** The filter uses paths. It can hide helpers and retain inline tests.
File measurements, scan coverage and Eval decisions still describe the scan.
The selection ring stays static. Strata fades in curved links on selection
unless the user requests reduced motion.

**Checks.** Test the last hidden edge, aggregate evidence, search, history,
an undecided grant without imports, a group pair without a contract, a
reverse window link without a premise and an external review digest.
