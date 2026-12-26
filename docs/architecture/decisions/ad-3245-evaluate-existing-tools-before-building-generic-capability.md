# AD-3245: Evaluate existing tools before building a generic capability

**Status.** Accepted. Owner decision of 2026-12-06. It extends the ladder in `AGENTS.md` ("does an installed
dependency solve it").

**Problem.** A review of the dependency manifests of ArchKeel and of the external tool Archify showed that agents
can write 500 lines of working code faster than they can evaluate a library that does the same job. Our own
TypeScript module resolution (about 2,050 lines of compiler rules) and our own Tarjan code are examples. The review
also showed that replacing them is not free: the TypeScript compiler needs a Node runtime that the wheel does not
ship, and `petgraph::tarjan_scc` overflowed the stack at 100,000 nodes. The question must be asked each time, with
evidence.

**Decision, 2026-12-26.** The owner replaces the four-question test with
[Search before you build](../../../AGENTS.md#the-principles). That rule owns the search,
evidence, approval and review requirements. ArchKeel retains architecture semantics.

**Rejected.**
- Replace our own code in advance without evidence. The two measured candidates did not meet the earlier criteria.
- A rule without evidence. It would only add opinion to review.

**Consequences.** The issue records the search and its measurements before review.
