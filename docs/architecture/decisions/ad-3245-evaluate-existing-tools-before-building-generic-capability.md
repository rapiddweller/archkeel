# AD-3245: Evaluate existing tools before building a generic capability

**Status.** Accepted. Owner decision of 2026-12-06. It extends the ladder in `AGENTS.md` ("does an installed
dependency solve it").

**Problem.** A review of the dependency manifests of ArchKeel and of the external tool Archify showed that agents
can write 500 lines of working code faster than they can evaluate a library that does the same job. Our own
TypeScript module resolution (about 2,050 lines of compiler rules) and our own Tarjan code are examples. The review
also showed that replacing them is not free: the TypeScript compiler needs a Node runtime that the wheel does not
ship, and `petgraph::tarjan_scc` overflowed the stack at 100,000 nodes. The question must be asked each time, with
evidence.

**Decision.**
1. Before an agent writes a generic technical capability, it evaluates established deterministic tools.
2. The PR text answers four questions. Does an established deterministic implementation exist? Can it remove our
   own code completely? Does it keep at least the same guarantees? Is the total cost lower, with dependencies,
   packaging and maintenance?
3. If one answer is no, the existing implementation stays. The PR text says why.
   Replacing commodity logic can keep a thin adapter that maps the tool to ArchKeel types. The adapter holds no
   second copy of the logic.
   A new capability with no existing implementation still needs a build-or-reuse decision. The PR text states
   that no implementation exists and how the search was done.
4. Own code for a generic capability needs a documented technical reason and executable evidence.
5. ArchKeel owns the architecture semantics. It does not own commodity algorithms.
6. An independent tool can be a test oracle. It is never a second source of truth.

**Rejected.**
- Replace our own code in advance. The two measured candidates did not pass question 3 or question 4.
- A rule without evidence. It would only add opinion to review.

**Consequences.** A review checks the four answers. A test that compares ArchKeel with an independent tool
(compiler, `cargo metadata`, `petgraph`) is welcome. It does not need a dependency in the product.
