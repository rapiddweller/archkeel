# AD-3220: Return directory node documents in contract read

The Core returns the parsed directory nodes by repository-relative path. It keeps the existing
projection for target consumers. Both come from the same assembled contract tree. The operation
does not collect source or evaluate rules.

The contract owner describes the node document schema from its typed rule and declaration
schemas and the rule catalog. The Core generates its response schema from that description.
Python checks that schema and retains the nodes without a second contract parser.

We reject the normalized comparison contract as the only response. It loses field presence and
the written document structure. We also reject an untyped node schema and a second rule model.

The schema checks document structure. The contract reader still owns semantic checks and tree
reference checks. The Core tests check collection and evaluation counters and refused trees.
The Python tests check all rule kinds, field presence, schema rejection and the real Core.
