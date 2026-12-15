# AD-4089 Link contract queries to published findings

The contract query followed access decisions but missed violations.
A user who copied a declaration from a finding could get zero links.

Explorer reads the published reference from each indexed violation.
It preserves separate findings, the source component and the locations.
SQLite checks the filters on each request. Explorer decodes only the
finding bodies on the requested page. A reference does not
prove that a declaration exists. Do not infer one from a binding.

`test_explorer_contract_basis.py` checks nested scope, rule selection,
pagination, distinct findings and a missing reference.
