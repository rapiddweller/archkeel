# AD-4447 Keep the evidence for a premise

The contract review links an approved premise to its pattern. It links
an external review to its digest. The compact verification view omits
the pattern and the review details.

Report stores the original evidence by rule for contract review. It keeps
the compact premises with the published verification view. Both come from
the same decision. A premise ID alone cannot identify a pattern.

Store format 32 requires both views. Rebuild older stores because the
reader cannot recover missing approval links. Eval decisions stay the same.
